//! A database of SQLite, read and written by its own functions: as little of it as files of map tiles need. It is the SQLite that
//! GDAL and PROJ have inside.

use std::ffi::{CStr, CString, c_int, c_void};
use std::path::Path;
use std::ptr::{self, NonNull};

use libsqlite3_sys as sqlite;

use crate::error::{Error, Result, printable};

/// An open database.
pub(crate) struct Database(NonNull<sqlite::sqlite3>);

/// A statement whose question marks are filled in each time it is run.
pub(crate) struct Statement<'a> {
    statement: NonNull<sqlite::sqlite3_stmt>,
    database: &'a Database,
}

/// What a question mark stands for.
pub(crate) enum Given<'a> {
    Whole(i64),
    Text(&'a str),
    Bytes(&'a [u8]),
}

/// A row that a statement has found, until it looks for the next one.
pub(crate) struct Row<'a, 'b>(&'a Statement<'b>);

impl Database {
    /// Opens one to read. Nothing is written into it or beside it, and a change that another program makes meanwhile is not
    /// noticed.
    pub(crate) fn read(path: &Path) -> Result<Database> {
        let mut name = String::from("file:");
        // A name that is told from the current folder would be one of the root of the drive below.
        let path = std::path::absolute(path).map_err(|error| Error::new(error.to_string()))?;
        let path = path
            .to_str()
            .ok_or_else(|| Error::new("its name holds characters that cannot be used"))?;
        // Three slashes before the letter of a Windows drive, and for a share the name of its computer after four.
        let mut path = match cfg!(windows) {
            true => path.replace('\\', "/"),
            false => path.to_owned(),
        };
        if cfg!(windows) && !path.starts_with('/') {
            path.insert(0, '/');
        }
        if path.starts_with('/') {
            name.push_str("//");
        }
        for letter in path.chars() {
            match letter {
                '%' => name.push_str("%25"),
                '?' => name.push_str("%3f"),
                '#' => name.push_str("%23"),
                letter => name.push(letter),
            }
        }
        name.push_str("?immutable=1");
        let database = open(
            &name,
            sqlite::SQLITE_OPEN_READONLY | sqlite::SQLITE_OPEN_URI,
        )?;
        // A view of the file can only use what is harmless.
        database.run("PRAGMA trusted_schema = OFF")?;
        Ok(database)
    }

    /// From now on, a statement that takes more steps than this is given up: a view of a file can go on forever.
    pub(crate) fn give_up_after(&self, steps: c_int) {
        unsafe extern "C" fn give_up(_: *mut c_void) -> c_int {
            1
        }
        // SAFETY: the database is open, and the function uses nothing of what it is given.
        unsafe {
            sqlite::sqlite3_progress_handler(self.0.as_ptr(), steps, Some(give_up), ptr::null_mut())
        };
    }

    /// Makes one in a new file, which only takes its place once it is complete: a write that is cut short leaves nothing that
    /// has to be repaired.
    pub(crate) fn create(path: &Path) -> Result<Database> {
        let name = path
            .to_str()
            .ok_or_else(|| Error::new("its name holds characters that cannot be used"))?;
        let database = open(
            name,
            sqlite::SQLITE_OPEN_READWRITE | sqlite::SQLITE_OPEN_CREATE,
        )?;
        database.run("PRAGMA journal_mode = OFF")?;
        database.run("PRAGMA synchronous = OFF")?;
        Ok(database)
    }

    /// Runs statements that find nothing.
    pub(crate) fn run(&self, statements: &str) -> Result<()> {
        let statements = text(statements)?;
        // SAFETY: the database is open, the text ends with a zero, and nothing is asked back.
        let outcome = unsafe {
            sqlite::sqlite3_exec(
                self.0.as_ptr(),
                statements.as_ptr(),
                None,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        match outcome {
            sqlite::SQLITE_OK => Ok(()),
            _ => Err(self.error()),
        }
    }

    pub(crate) fn prepare(&self, statement: &str) -> Result<Statement<'_>> {
        let statement = text(statement)?;
        let mut prepared = ptr::null_mut();
        // SAFETY: the database is open and the text ends with a zero. The statement is given up before the database, which it
        // borrows.
        unsafe {
            sqlite::sqlite3_prepare_v2(
                self.0.as_ptr(),
                statement.as_ptr(),
                -1,
                &mut prepared,
                ptr::null_mut(),
            )
        };
        let statement = NonNull::new(prepared).ok_or_else(|| self.error())?;
        Ok(Statement {
            statement,
            database: self,
        })
    }

    fn error(&self) -> Error {
        // SAFETY: the database is open.
        if unsafe { sqlite::sqlite3_errcode(self.0.as_ptr()) } == sqlite::SQLITE_INTERRUPT {
            return Error::new(
                "looking through it takes too long: it may hold a view without an end",
            );
        }
        // SAFETY: the database is open. The text ends with a zero, and is copied before another call.
        let message = unsafe { CStr::from_ptr(sqlite::sqlite3_errmsg(self.0.as_ptr())) };
        Error::new(printable(&message.to_string_lossy()))
    }

    /// A full disk can show only here.
    pub(crate) fn close(self) -> Result<()> {
        // SAFETY: the database is open, and no statement of it is left, since each borrows it.
        let outcome = unsafe { sqlite::sqlite3_close(self.0.as_ptr()) };
        let closed = match outcome {
            sqlite::SQLITE_OK => {
                std::mem::forget(self);
                return Ok(());
            }
            _ => self.error(),
        };
        Err(closed)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        // SAFETY: the database is open, and no statement of it is left.
        unsafe { sqlite::sqlite3_close(self.0.as_ptr()) };
    }
}

fn open(name: &str, flags: c_int) -> Result<Database> {
    let name = text(name)?;
    let mut opened = ptr::null_mut();
    // SAFETY: the name ends with a zero. What is opened is ours to close, also when it could not be opened.
    let outcome = unsafe {
        sqlite::sqlite3_open_v2(
            name.as_ptr(),
            &mut opened,
            flags | sqlite::SQLITE_OPEN_NOMUTEX,
            ptr::null(),
        )
    };
    let database = Database(NonNull::new(opened).ok_or_else(|| Error::new("not enough memory"))?);
    match outcome {
        sqlite::SQLITE_OK => Ok(database),
        _ => Err(database.error()),
    }
}

fn text(text: &str) -> Result<CString> {
    CString::new(text).map_err(|_| Error::new("a name holds a zero byte"))
}

impl Statement<'_> {
    /// Fills in the question marks and looks for the first row.
    pub(crate) fn first(&mut self, given: &[Given]) -> Result<Option<Row<'_, '_>>> {
        let statement = self.statement.as_ptr();
        // SAFETY: the statement is whole. What an earlier run said does not matter to this one.
        unsafe { sqlite::sqlite3_reset(statement) };
        for (index, given) in given.iter().enumerate() {
            let place = index as c_int + 1;
            let length = |length: usize| {
                c_int::try_from(length).map_err(|_| Error::new("it is too large for a database"))
            };
            // SAFETY: SQLite copies the text and the bytes, whose lengths are given.
            let outcome = unsafe {
                match given {
                    Given::Whole(number) => sqlite::sqlite3_bind_int64(statement, place, *number),
                    Given::Text(text) => sqlite::sqlite3_bind_text(
                        statement,
                        place,
                        text.as_ptr().cast(),
                        length(text.len())?,
                        sqlite::SQLITE_TRANSIENT(),
                    ),
                    Given::Bytes(bytes) => sqlite::sqlite3_bind_blob(
                        statement,
                        place,
                        bytes.as_ptr().cast(),
                        length(bytes.len())?,
                        sqlite::SQLITE_TRANSIENT(),
                    ),
                }
            };
            if outcome != sqlite::SQLITE_OK {
                return Err(self.database.error());
            }
        }
        self.next()
    }

    /// Looks for the next row.
    pub(crate) fn next(&mut self) -> Result<Option<Row<'_, '_>>> {
        // SAFETY: the statement is whole.
        match unsafe { sqlite::sqlite3_step(self.statement.as_ptr()) } {
            sqlite::SQLITE_ROW => Ok(Some(Row(self))),
            sqlite::SQLITE_DONE => Ok(None),
            _ => Err(self.database.error()),
        }
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        // SAFETY: the statement is whole, and its database is still open.
        unsafe { sqlite::sqlite3_finalize(self.statement.as_ptr()) };
    }
}

impl Row<'_, '_> {
    fn is(&self, column: c_int, kind: c_int) -> bool {
        // SAFETY: the statement stands at a row. A column that it lacks counts as empty.
        unsafe { sqlite::sqlite3_column_type(self.0.statement.as_ptr(), column) == kind }
    }

    /// `None` for anything but a whole number.
    pub(crate) fn whole(&self, column: c_int) -> Option<i64> {
        // SAFETY: as above.
        self.is(column, sqlite::SQLITE_INTEGER)
            .then(|| unsafe { sqlite::sqlite3_column_int64(self.0.statement.as_ptr(), column) })
    }

    /// `None` when it is empty. A number is given as text too.
    pub(crate) fn text(&self, column: c_int) -> Option<String> {
        let bytes = match self.is(column, sqlite::SQLITE_NULL) {
            true => return None,
            // SAFETY: as above. The text is asked for before its length, as SQLite wants it, and copied before another call.
            false => unsafe {
                let start = sqlite::sqlite3_column_text(self.0.statement.as_ptr(), column);
                let length = sqlite::sqlite3_column_bytes(self.0.statement.as_ptr(), column);
                match start.is_null() || length <= 0 {
                    true => &[],
                    false => std::slice::from_raw_parts(start, length as usize),
                }
            },
        };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    /// `None` for anything but bytes.
    pub(crate) fn bytes(&self, column: c_int) -> Option<&[u8]> {
        if !self.is(column, sqlite::SQLITE_BLOB) {
            return None;
        }
        // SAFETY: as above. The bytes stay until the statement looks for another row, which needs it unborrowed.
        Some(unsafe {
            let start = sqlite::sqlite3_column_blob(self.0.statement.as_ptr(), column);
            let length = sqlite::sqlite3_column_bytes(self.0.statement.as_ptr(), column);
            match start.is_null() || length <= 0 {
                true => &[],
                false => std::slice::from_raw_parts(start.cast(), length as usize),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back_and_a_reader_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        // These mean something in the address that SQLite is given.
        let path = folder.path().join("50% of #1 ä.db");
        let database = Database::create(&path).unwrap();
        database
            .run("CREATE TABLE all_of_it (number INTEGER, name TEXT, bytes BLOB)")
            .unwrap();
        let mut insert = database
            .prepare("INSERT INTO all_of_it VALUES (?, ?, ?)")
            .unwrap();
        for (number, name, bytes) in [(7, "it's", &b"\0\x01"[..]), (-3, "", b"")] {
            let given = [Given::Whole(number), Given::Text(name), Given::Bytes(bytes)];
            assert!(insert.first(&given).unwrap().is_none());
        }
        drop(insert);
        database.close().unwrap();

        let database = Database::read(&path).unwrap();
        let mut all = database
            .prepare("SELECT number, name, bytes FROM all_of_it ORDER BY number DESC")
            .unwrap();
        let row = all.first(&[]).unwrap().unwrap();
        assert_eq!(row.whole(0), Some(7));
        assert_eq!(row.text(1).as_deref(), Some("it's"));
        assert_eq!(row.bytes(2), Some(&b"\0\x01"[..]));
        // Of another kind than asked for.
        assert_eq!(
            (row.whole(1), row.bytes(0), row.text(9)),
            (None, None, None)
        );
        let row = all.next().unwrap().unwrap();
        assert_eq!((row.whole(0), row.text(1)), (Some(-3), Some(String::new())));
        assert!(all.next().unwrap().is_none());
        let error = database.run("DELETE FROM all_of_it").unwrap_err();
        assert!(error.to_string().contains("readonly"), "{error}");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_file_that_is_no_database_or_is_not_there_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("text.db");
        assert!(Database::read(&path).is_err());
        std::fs::write(
            &path,
            "no database at all, but long enough to look at".repeat(50),
        )
        .unwrap();
        let error = Database::read(&path)
            .and_then(|database| database.prepare("SELECT * FROM sqlite_master").map(|_| ()))
            .unwrap_err();
        assert!(error.to_string().contains("not a database"), "{error}");
    }
}
