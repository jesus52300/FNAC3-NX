use crate::{Error, Result};

#[derive(Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn set_pos(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(Error(format!(
                "read past end: wanted {} bytes at {:#x}, {} left",
                n,
                self.pos,
                self.remaining()
            )));
        }
        let out = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.take(n).map(|_| ())
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    pub fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub fn f64(&mut self) -> Result<f64> {
        let b = self.take(8)?;
        Ok(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn ascii(&mut self, n: usize) -> Result<&'a [u8]> {
        self.take(n)
    }

    /// Null-terminated UTF-16 string (Fusion's "Yuniversal" strings are wide).
    pub fn wstring(&mut self) -> Result<String> {
        let mut out = String::new();
        loop {
            if self.remaining() < 2 {
                return Ok(out);
            }
            let c = self.u16()?;
            if c == 0 {
                return Ok(out);
            }
            out.push(char::from_u32(c as u32).unwrap_or('\u{fffd}'));
        }
    }

    /// Null-terminated ASCII string.
    pub fn cstring(&mut self) -> Result<String> {
        let mut out = String::new();
        loop {
            if self.remaining() < 1 {
                return Ok(out);
            }
            let c = self.u8()?;
            if c == 0 {
                return Ok(out);
            }
            out.push(c as char);
        }
    }

    pub fn color(&mut self) -> Result<u32> {
        self.u32()
    }

    pub fn at(&self) -> &'a [u8] {
        self.data
    }
}
