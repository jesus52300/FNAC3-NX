//! The Ini object (`kcini.mfx`): the game's save file.
//!
//! The frontend loads and saves the file. Group names and keys ignore case,
//! like the Windows profile functions.

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Default)]
pub struct Ini {
    /// Group the events selected.
    pub group: String,
    /// `(group, key, value)` in file order.
    pub values: Vec<(String, String, String)>,
    /// True after the game changed a value, so the frontend saves the file.
    pub dirty: bool,
}

impl Ini {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(g, k, _)| g.eq_ignore_ascii_case(&self.group) && k.eq_ignore_ascii_case(key))
            .map(|(_, _, v)| v.as_str())
    }

    /// Integer value of a key in the selected group, 0 when it is missing.
    /// Like C's `atoi`, it stops at the first character that is not a digit.
    pub fn number(&self, key: &str) -> i32 {
        let text = self.get(key).unwrap_or("").trim_start();
        let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        let value = digits[..end].parse::<i64>().unwrap_or(0);
        (if text.starts_with('-') { -value } else { value }) as i32
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.dirty = true;
        let group = self.group.clone();
        self.insert(&group, key, value);
    }

    fn insert(&mut self, group: &str, key: &str, value: &str) {
        let known = self
            .values
            .iter_mut()
            .find(|(g, k, _)| g.eq_ignore_ascii_case(group) && k.eq_ignore_ascii_case(key));
        match known {
            Some(entry) => entry.2 = value.into(),
            None => self.values.push((group.into(), key.into(), value.into())),
        }
    }

    pub fn delete_group(&mut self, group: &str) {
        self.dirty = true;
        self.values.retain(|(g, _, _)| !g.eq_ignore_ascii_case(group));
    }

    /// Replace the state with the text of an INI file.
    pub fn load(&mut self, text: &str) {
        self.values.clear();
        let mut group = String::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                group = name.trim().into();
            } else if let Some((key, value)) = line.split_once('=') {
                self.insert(&group, key.trim(), value.trim_start());
            }
        }
        self.dirty = false;
    }

    /// Text of the INI file. Groups and keys keep the order they came in.
    pub fn text(&self) -> String {
        let mut groups: Vec<&str> = Vec::new();
        for (g, _, _) in &self.values {
            if !groups.iter().any(|x| x.eq_ignore_ascii_case(g)) {
                groups.push(g);
            }
        }
        let mut out = String::new();
        for group in groups {
            out += &alloc::format!("[{}]\r\n", group);
            for (_, k, v) in self.values.iter().filter(|(g, _, _)| g.eq_ignore_ascii_case(group)) {
                out += &alloc::format!("{}={}\r\n", k, v);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_and_erase() {
        let mut ini = Ini::default();
        ini.load("[fivecandys3]\r\nLevel=3\r\n; note\r\nneg = -12x\r\n[other]\r\nlevel=9\r\n");
        ini.group = "FiveCandys3".into();
        assert_eq!((ini.number("level"), ini.number("neg"), ini.number("none")), (3, -12, 0));
        assert!(!ini.dirty);
        ini.set("LEVEL", "4");
        ini.set("1st", "1");
        assert!(ini.dirty);
        let text = ini.text();
        assert_eq!(text, "[fivecandys3]\r\nLevel=4\r\nneg=-12x\r\n1st=1\r\n[other]\r\nlevel=9\r\n");
        ini.delete_group("fivecandys3");
        assert_eq!(ini.text(), "[other]\r\nlevel=9\r\n");
    }
}
