//! Layers that are computed while they are read: virtual rasters of GDAL whose bands a function of ours works out.

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;
    use std::sync::{Mutex, Once};

    use gdal::{Dataset, DriverManager};
    use gdal_sys::{CPLErr, CSLConstList, GDALDataType};

    /// What the probe was given, call by call: the size asked for, and its arguments.
    static SEEN: Mutex<Vec<(usize, usize, Vec<String>)>> = Mutex::new(Vec::new());

    /// The sum of each pixel and the eight around it, which come as nine sources.
    unsafe extern "C" fn probe(
        sources: *mut *mut c_void,
        count: c_int,
        out: *mut c_void,
        width: c_int,
        height: c_int,
        source_type: GDALDataType::Type,
        out_type: GDALDataType::Type,
        pixel_space: c_int,
        line_space: c_int,
        arguments: CSLConstList,
    ) -> CPLErr::Type {
        let (width, height) = (width as usize, height as usize);
        let mut list = Vec::new();
        let mut at = arguments;
        while !at.is_null() && !unsafe { *at }.is_null() {
            list.push(
                unsafe { CStr::from_ptr(*at) }
                    .to_string_lossy()
                    .into_owned(),
            );
            at = unsafe { at.add(1) };
        }
        SEEN.lock().unwrap().push((width, height, list));
        if count != 9
            || source_type != GDALDataType::GDT_Float64
            || out_type != GDALDataType::GDT_Float64
        {
            return CPLErr::CE_Failure;
        }
        let sources = unsafe { std::slice::from_raw_parts(sources, 9) };
        for row in 0..height {
            for column in 0..width {
                let index = row * width + column;
                let sum: f64 = (sources.iter())
                    .map(|&source| unsafe { *(source as *const f64).add(index) })
                    .sum();
                let place = row * line_space as usize + column * pixel_space as usize;
                unsafe { *(out as *mut u8).add(place).cast::<f64>() = sum };
            }
        }
        CPLErr::CE_None
    }

    fn register() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let name = CString::new("geotiffy_probe").unwrap();
            let wanted = CString::new(
                "<PixelFunctionArgumentsList><Argument type='builtin' value='xoff'/>\
                 <Argument type='builtin' value='yoff'/><Argument type='builtin' value='geotransform'/>\
                 </PixelFunctionArgumentsList>",
            )
            .unwrap();
            let done = unsafe {
                gdal_sys::GDALAddDerivedBandPixelFuncWithArgs(
                    name.as_ptr(),
                    Some(probe),
                    wanted.as_ptr() as *const c_char,
                )
            };
            assert_eq!(done, CPLErr::CE_None);
        });
    }

    /// The band shifted by one pixel each way, as nine sources, of the raster or of one of its overviews.
    fn nine(
        path: &Path,
        (width, height): (usize, usize),
        level: Option<usize>,
        transform: [f64; 6],
        overview: &str,
    ) -> String {
        let opening = level.map_or(String::new(), |level| {
            format!("<OpenOptions><OOI key='OVERVIEW_LEVEL'>{level}</OOI></OpenOptions>")
        });
        let mut sources = String::new();
        for down in -1_isize..=1 {
            for across in -1_isize..=1 {
                let (from_x, to_x) = (across.max(0), (-across).max(0));
                let (from_y, to_y) = (down.max(0), (-down).max(0));
                let (w, h) = (width - across.unsigned_abs(), height - down.unsigned_abs());
                sources += &format!(
                    "<SimpleSource><SourceFilename>{}</SourceFilename>{opening}<SourceBand>1</SourceBand>\
                     <SrcRect xOff='{from_x}' yOff='{from_y}' xSize='{w}' ySize='{h}'/>\
                     <DstRect xOff='{to_x}' yOff='{to_y}' xSize='{w}' ySize='{h}'/></SimpleSource>",
                    path.display()
                );
            }
        }
        let [x, a, b, y, c, d] = transform;
        format!(
            "<VRTDataset rasterXSize='{width}' rasterYSize='{height}'>\
             <GeoTransform>{x}, {a}, {b}, {y}, {c}, {d}</GeoTransform>\
             <VRTRasterBand dataType='Float64' band='1' subClass='VRTDerivedRasterBand'>\
             <PixelFunctionType>geotiffy_probe</PixelFunctionType>\
             <PixelFunctionArguments width='{width}' height='{height}'/>\
             <SourceTransferType>Float64</SourceTransferType>{sources}{overview}\
             </VRTRasterBand></VRTDataset>"
        )
    }

    #[test]
    fn a_pixel_function_is_given_a_border_and_where_its_request_begins() {
        register();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("heights.tif");
        let (width, height) = (16, 12);
        {
            let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
            let mut file = driver
                .create_with_band_type::<f64, _>(&path, width, height, 1)
                .unwrap();
            file.set_geo_transform(&[1000.0, 2.0, 0.0, 5000.0, 0.0, -2.0])
                .unwrap();
            let values: Vec<f64> = (0..width * height)
                .map(|index| (1 + index % width + 100 * (index / width)) as f64)
                .collect();
            let mut buffer = gdal::raster::Buffer::new((width, height), values);
            file.rasterband(1)
                .unwrap()
                .write((0, 0), (width, height), &mut buffer)
                .unwrap();
            file.build_overviews("NEAREST", &[2], &[]).unwrap();
        }
        let level = folder.path().join("level.vrt");
        std::fs::write(
            &level,
            nine(
                &path,
                (8, 6),
                Some(0),
                [1000.0, 4.0, 0.0, 5000.0, 0.0, -4.0],
                "",
            ),
        )
        .unwrap();
        let overview = format!(
            "<Overview><SourceFilename>{}</SourceFilename><SourceBand>1</SourceBand></Overview>",
            level.display()
        );
        let vrt = nine(
            &path,
            (width, height),
            None,
            [1000.0, 2.0, 0.0, 5000.0, 0.0, -2.0],
            &overview,
        );
        let live = Dataset::open(&vrt).unwrap();
        let band = live.rasterband(1).unwrap();
        let read = |window: (isize, isize), size: (usize, usize), into: (usize, usize)| {
            SEEN.lock().unwrap().clear();
            let values = band.read_as::<f64>(window, size, into, None).unwrap();
            let seen = SEEN.lock().unwrap().clone();
            (values.data().to_vec(), seen)
        };
        // Each value is 1 + its column + 100 times its row, so nine around a pixel make nine times its own.
        let around = |column: usize, row: usize| 9.0 * (1 + column + 100 * row) as f64;
        let arguments = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();

        let (whole, seen) = read((0, 0), (16, 12), (16, 12));
        assert_eq!(whole[2 * 16 + 1], around(1, 2));
        // Beyond the edge a source has nothing, which the function tells by the size of the raster.
        assert_eq!(whole[2 * 16], 1209.0);
        let expected = [
            "width=16",
            "height=12",
            "xoff=0",
            "yoff=0",
            "geotransform=1000, 2, 0, 5000, 0, -2",
        ];
        assert_eq!(seen, [(16, 12, arguments(&expected))]);

        // The pixels around a part are there, also across its edges.
        let (part, seen) = read((4, 2), (4, 4), (4, 4));
        assert_eq!(part[0], around(4, 2));
        assert_eq!(seen[0].2[2..4], arguments(&["xoff=4", "yoff=2"]));

        // Halved, it is read from the level with the pixels of an overview, one to one, which says how large they are.
        let (halved, seen) = read((0, 0), (16, 12), (8, 6));
        assert_eq!(halved[8 + 1], around(2, 2));
        let expected = [
            "width=8",
            "height=6",
            "xoff=0",
            "yoff=0",
            "geotransform=1000, 4, 0, 5000, 0, -4",
        ];
        assert_eq!(seen, [(8, 6, arguments(&expected))]);

        // Reduced by less than half, the function is given pixels further apart than it is told: such reads go through a
        // level one to one.
        let (_, seen) = read((0, 0), (16, 12), (11, 7));
        assert_eq!((seen[0].0, &seen[0].2[0]), (11, &"width=16".to_owned()));
    }
}
