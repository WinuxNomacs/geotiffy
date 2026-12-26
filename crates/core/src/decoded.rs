//! Files that GDAL cannot read here: JPEG 2000, JPEG XL, GeoTIFFs with JPEG XL inside, SRTM heights and XYZ text. GDAL is given a file that does
//! not exist on the disk, a TIFF without compression, and the parts of it that GDAL reads are decoded then. So everything GDAL
//! can do with a TIFF file works: its smaller versions, its masks, and files beside it such as a world file.

mod boxes;
mod file;
mod georeference;
mod jpeg2000;
mod jpeg_xl;
mod picture;
mod srtm;
mod tiff;
mod units;
mod xyz;

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;

use crate::engine;
use crate::error::{Error, Result};
use file::{Reader, Virtual};

/// What the names of such files start with.
const PREFIX: &CStr = c"/vsigeotiffy/";

/// The most bytes that are decoded at once, four for each number.
const MOST_DECODED: u64 = 1024 * 1024 * 1024;

/// What [`crate::RasterInfo::format`] says of a TIFF file that is decoded here.
pub(crate) const TIFF_WITH_JPEG_XL: &str = "GeoTIFF with JPEG XL";

/// The name of the file that GDAL opens for a picture that is decoded here, the kind of picture, and its compression. `None`
/// for any other file.
pub(crate) fn stand_in(
    path: &Path,
) -> Result<Option<(String, &'static str, Option<&'static str>)>> {
    let file = Virtual::open(path)?;
    let Some((format, compression)) = file.kind() else {
        return Ok(None);
    };
    let path = path
        .to_str()
        .ok_or_else(|| Error::new("its name holds letters that cannot be read"))?;
    let name = format!("{}{path}", PREFIX.to_string_lossy());
    Ok(Some((name, format, compression)))
}

/// Whether the file starts as a JPEG 2000 or JPEG XL file does, or has the name of SRTM heights or of XYZ text and nothing in it
/// that speaks against that.
pub(crate) fn is_picture(path: &Path) -> bool {
    use std::io::Read as _;
    let mut head = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(12).read_to_end(&mut head));
    let is_named_so =
        srtm::is_named_so(path) || xyz::is_named_so(path) && !head.is_empty() && !head.contains(&0);
    read.is_ok()
        && (is_named_so
            || [
                jpeg2000::SIGNATURE,
                jpeg2000::BARE_SIGNATURE,
                jpeg_xl::SIGNATURE,
                jpeg_xl::BARE_SIGNATURE,
            ]
            .iter()
            .any(|signature| head.starts_with(signature)))
}

/// Tells GDAL how such files are read. Called once, before anything else.
pub(crate) fn register() {
    // SAFETY: GDAL gives a structure of its own size, copies what is put in, and takes it back. The functions live as long as
    // the program.
    unsafe {
        let functions = gdal_sys::VSIAllocFilesystemPluginCallbacksStruct();
        (*functions).stat = Some(stat);
        (*functions).open = Some(open);
        (*functions).tell = Some(tell);
        (*functions).seek = Some(seek);
        (*functions).read = Some(read);
        (*functions).eof = Some(eof);
        (*functions).error = Some(error);
        (*functions).clear_err = Some(clear);
        (*functions).close = Some(close);
        let installed = gdal_sys::VSIInstallPluginHandler(PREFIX.as_ptr(), functions);
        gdal_sys::VSIFreeFilesystemPluginCallbacksStruct(functions);
        assert_eq!(installed, 0, "GDAL takes the way to read decoded files");
    }
}

/// An open file, as GDAL knows it.
struct Handle {
    file: Arc<Virtual>,
    at: u64,
    is_at_end: bool,
    has_failed: bool,
    reader: Reader,
}

/// The file behind a name. GDAL leaves out the prefix.
unsafe fn path_of(name: *const c_char) -> Option<PathBuf> {
    // SAFETY: GDAL gives a text that ends with a zero.
    let name = unsafe { CStr::from_ptr(name) }.to_str().ok()?;
    let name = name.strip_prefix(PREFIX.to_str().ok()?).unwrap_or(name);
    #[cfg(unix)]
    let name = format!("/{}", name.trim_start_matches('/'));
    Some(PathBuf::from(name)).filter(|path| path.is_absolute())
}

/// A picture is said to be as long as it is on the disk, which is only looked at to learn that it exists.
unsafe extern "C" fn stat(
    _: *mut c_void,
    name: *const c_char,
    about: *mut gdal_sys::VSIStatBufL,
    flags: c_int,
) -> c_int {
    // SAFETY: as for the names, and GDAL fills the structure of its own.
    unsafe {
        let path = path_of(name).and_then(|path| CString::new(path.to_str()?).ok());
        match path {
            Some(path) => gdal_sys::VSIStatExL(path.as_ptr(), about, flags),
            None => -1,
        }
    }
}

unsafe extern "C" fn open(
    _: *mut c_void,
    name: *const c_char,
    access: *const c_char,
) -> *mut c_void {
    // SAFETY: GDAL gives texts that end with a zero.
    let (path, access) = unsafe { (path_of(name), CStr::from_ptr(access)) };
    if access
        .to_bytes()
        .iter()
        .any(|letter| b"wa+".contains(letter))
    {
        return ptr::null_mut();
    }
    let opened = catch_unwind(|| path.and_then(|path| Virtual::open(&path).ok()));
    match opened.ok().flatten() {
        Some(file) => Box::into_raw(Box::new(Handle {
            file,
            at: 0,
            is_at_end: false,
            has_failed: false,
            reader: Reader::default(),
        }))
        .cast(),
        None => ptr::null_mut(),
    }
}

/// # Safety
///
/// `handle` is one that [`open`] gave and [`close`] has not taken back, and GDAL uses it in one thread at a time.
unsafe fn handle<'a>(handle: *mut c_void) -> &'a mut Handle {
    // SAFETY: as the caller promises.
    unsafe { &mut *handle.cast::<Handle>() }
}

unsafe extern "C" fn tell(file: *mut c_void) -> gdal_sys::vsi_l_offset {
    // SAFETY: GDAL passes a handle of ours.
    unsafe { handle(file) }.at as gdal_sys::vsi_l_offset
}

unsafe extern "C" fn seek(file: *mut c_void, by: gdal_sys::vsi_l_offset, from: c_int) -> c_int {
    // SAFETY: GDAL passes a handle of ours.
    let handle = unsafe { handle(file) };
    let start = match from {
        0 => 0,
        1 => handle.at,
        _ => handle.file.length(),
    };
    handle.is_at_end = false;
    handle.at = start.wrapping_add(by);
    0
}

unsafe extern "C" fn read(file: *mut c_void, to: *mut c_void, size: usize, count: usize) -> usize {
    // SAFETY: GDAL passes a handle of ours, and room for as much as it asks for.
    let (handle, to) = unsafe {
        let bytes = size.saturating_mul(count);
        if bytes == 0 {
            return 0;
        }
        // It is only written to.
        ptr::write_bytes(to.cast::<u8>(), 0, bytes);
        (
            handle(file),
            std::slice::from_raw_parts_mut(to.cast::<u8>(), bytes),
        )
    };
    let mut done = 0;
    while done < to.len() {
        let Handle {
            file, at, reader, ..
        } = &mut *handle;
        let outcome = catch_unwind(AssertUnwindSafe(|| file.read(*at, &mut to[done..], reader)));
        match outcome {
            Ok(Ok(0)) => {
                handle.is_at_end = true;
                break;
            }
            Ok(Ok(more)) => {
                done += more;
                handle.at += more as u64;
            }
            failed => {
                let reason = match failed {
                    Ok(Err(error)) => error.to_string(),
                    _ => "decoding it stopped unexpectedly".into(),
                };
                engine::keep_reason(reason);
                handle.has_failed = true;
                break;
            }
        }
    }
    done / size
}

unsafe extern "C" fn eof(file: *mut c_void) -> c_int {
    // SAFETY: GDAL passes a handle of ours.
    unsafe { handle(file) }.is_at_end.into()
}

unsafe extern "C" fn error(file: *mut c_void) -> c_int {
    // SAFETY: GDAL passes a handle of ours.
    unsafe { handle(file) }.has_failed.into()
}

unsafe extern "C" fn clear(file: *mut c_void) {
    // SAFETY: GDAL passes a handle of ours.
    let handle = unsafe { handle(file) };
    (handle.is_at_end, handle.has_failed) = (false, false);
}

unsafe extern "C" fn close(file: *mut c_void) -> c_int {
    // SAFETY: GDAL passes a handle of ours, for the last time.
    drop(unsafe { Box::from_raw(file.cast::<Handle>()) });
    0
}
