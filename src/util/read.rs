use alloc::format;
use std::io;
use std::io::ErrorKind::{Interrupted, UnexpectedEof};

/// Reads a single byte from the `Read`.
#[inline(always)]
pub(crate) fn read_single_byte<R>(r: &mut R) -> Result<u8, io::Error>
where
    R: io::Read + ?Sized,
{
    if let Some(b) = read_optional_byte(r)? {
        Ok(b)
    } else {
        Err(io::Error::from(UnexpectedEof))
    }
}

/// Reads an optional byte from the `Read`.
///
/// Returns `None` when the `Read` has no more data.
#[inline]
pub(crate) fn read_optional_byte<R>(r: &mut R) -> Result<Option<u8>, io::Error>
where
    R: io::Read + ?Sized,
{
    let mut buffer: [u8; 1] = [0];
    loop {
        match r.read(&mut buffer) {
            Ok(0) => return Ok(None),
            Ok(1) => return Ok(Some(buffer[0])),
            Ok(c) => return Err(invalid_read_len_error(c, buffer.len())),
            Err(error) if error.kind() == Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Creates the error for a `Read` that reported more bytes than fit in its buffer.
#[cold]
#[inline(never)]
fn invalid_read_len_error(read: usize, buffer_len: usize) -> io::Error {
    io::Error::other(format!(
        "invalid std::io::Read::read bytes read: {read} (buffer_len={buffer_len})"
    ))
}

#[cfg(test)]
mod tests {
    use crate::util::{read_optional_byte, read_single_byte};
    use std::error::Error;
    use std::io::{Cursor, ErrorKind};

    #[test]
    fn fn_read_single_byte() {
        let data: Vec<u8> = vec![0xFF; 1];
        let mut data: Cursor<Vec<u8>> = Cursor::new(data);

        match read_single_byte(&mut data) {
            Ok(b) => assert_eq!(b, 0xFF),
            Err(error) => panic!("{error:#?}"),
        }

        match read_single_byte(&mut data) {
            Ok(b) => panic!("b={b}"),
            Err(error) => assert_eq!(error.kind(), ErrorKind::UnexpectedEof),
        }
    }

    #[test]
    fn fn_read_optional_byte() -> Result<(), Box<dyn Error>> {
        let data: Vec<u8> = vec![0xFF; 1];
        let mut data: Cursor<Vec<u8>> = Cursor::new(data);

        match read_optional_byte(&mut data)? {
            Some(b) => assert_eq!(b, 0xFF),
            None => panic!(""),
        }

        if let Some(b) = read_optional_byte(&mut data)? {
            panic!("b={b}")
        }

        Ok(())
    }
}
