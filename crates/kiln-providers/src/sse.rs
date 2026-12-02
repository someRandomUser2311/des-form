//! Minimal Server-Sent Events parser: yields the `data` of each event.

#[derive(Default)]
pub(crate) struct SseParser {
    buf: Vec<u8>,
    data: Vec<String>,
}

/// Upper bound for a single line, so a misbehaving server can't grow memory forever.
const MAX_LINE: usize = 8 * 1024 * 1024;

impl SseParser {
    /// Feed bytes; returns the data payloads of events completed by them.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut start = 0;
        while let Some(pos) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let mut line = &self.buf[start..start + pos];
            if line.last() == Some(&b'\r') {
                line = &line[..line.len() - 1];
            }
            let line = String::from_utf8_lossy(line).into_owned();
            start += pos + 1;
            self.line(&line, &mut out);
        }
        self.buf.drain(..start);
        if self.buf.len() > MAX_LINE {
            return Err("an event line exceeded 8 MB".into());
        }
        Ok(out)
    }

    /// End of stream: dispatch an event that wasn't followed by a blank line.
    pub(crate) fn finish(&mut self) -> Option<String> {
        if !self.buf.is_empty() {
            let line = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).into_owned();
            let mut out = Vec::new();
            self.line(line.trim_end_matches('\r'), &mut out);
        }
        (!self.data.is_empty()).then(|| std::mem::take(&mut self.data).join("\n"))
    }

    fn line(&mut self, line: &str, out: &mut Vec<String>) {
        if line.is_empty() {
            if !self.data.is_empty() {
                out.push(std::mem::take(&mut self.data).join("\n"));
            }
            return;
        }
        if line.starts_with(':') {
            return; // comment / keep-alive
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        if field == "data" {
            self.data.push(value.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_chunks() {
        let mut p = SseParser::default();
        assert!(p.push(b"data: {\"a\"").unwrap().is_empty());
        assert_eq!(
            p.push(b":1}\r\n\r\n: ping\n\nevent: x\ndata:2\ndata: 3\n\n")
                .unwrap(),
            vec!["{\"a\":1}".to_string(), "2\n3".to_string()]
        );
        assert!(p.push(b"data: [DONE]").unwrap().is_empty());
        assert_eq!(p.finish().as_deref(), Some("[DONE]"));
    }

    #[test]
    fn utf8_split_mid_character() {
        let mut p = SseParser::default();
        let s = "data: héllo\n\n".as_bytes();
        assert!(p.push(&s[..8]).unwrap().is_empty());
        assert_eq!(p.push(&s[8..]).unwrap(), vec!["héllo".to_string()]);
    }
}
