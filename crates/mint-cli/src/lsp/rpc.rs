//! The message layer: `Content-Length` framing and JSON-RPC 2.0 shapes.
//!
//! Hand-written on `serde_json` (D135). Nothing here knows about Mint; it is
//! the part of the server that reads bytes it does not control, so every
//! failure is a value, never a panic, and no input makes it allocate more
//! than `MAX_BODY`.
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

/// The largest message body the server accepts. A larger `Content-Length` is
/// skipped without being buffered. Editors send whole documents in one
/// message, so this has to be generous; 64 MB is far beyond any source file.
pub const MAX_BODY: usize = 64 * 1024 * 1024;

/// The longest header block (all header lines of one message).
const MAX_HEADER: usize = 16 * 1024;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
pub const SERVER_NOT_INITIALIZED: i64 = -32002;
pub const REQUEST_CANCELLED: i64 = -32800;

/// What reading one frame produced.
#[derive(Debug, PartialEq)]
pub enum Frame {
    /// A complete body (not yet parsed as JSON).
    Body(Vec<u8>),
    /// The header block was unusable, or the body was too large; the reader
    /// has moved past it and the next call reads the next frame.
    Malformed(String),
    /// The input ended. `true` when it ended inside a message.
    End(bool),
}

/// Read one `Content-Length`-framed message.
///
/// Header lines end in `\r\n` (a bare `\n` is accepted). Unknown headers are
/// ignored. An I/O error is reported as the end of the input: there is
/// nothing to resynchronise on.
pub fn read_frame(input: &mut impl BufRead) -> Frame {
    let mut length: Option<usize> = None;
    let mut problem: Option<String> = None;
    let mut header_bytes = 0usize;
    let mut saw_any = false;
    loop {
        let mut line = Vec::new();
        // `take` bounds one header line; a line without an end is cut there.
        let read = match input
            .by_ref()
            .take((MAX_HEADER + 1) as u64)
            .read_until(b'\n', &mut line)
        {
            Ok(read) => read,
            Err(_) => return Frame::End(saw_any),
        };
        if read == 0 {
            return Frame::End(saw_any);
        }
        saw_any = true;
        header_bytes += read;
        if header_bytes > MAX_HEADER {
            // Not a header block at all (a stream of bytes with no blank
            // line). Give up on this stretch; the caller reports it once and
            // the next call starts fresh.
            return Frame::Malformed("header block longer than 16 KB".to_owned());
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            break;
        }
        match text.split_once(':') {
            Some((name, value)) if name.trim().eq_ignore_ascii_case("content-length") => {
                match value.trim().parse::<usize>() {
                    Ok(value) => length = Some(value),
                    Err(_) => problem = Some(format!("Content-Length is not a number: {value:?}")),
                }
            }
            Some(_) => {}
            None => problem = Some("header line without a colon".to_owned()),
        }
    }
    let Some(length) = length else {
        return Frame::Malformed(
            problem.unwrap_or_else(|| "message without a Content-Length header".to_owned()),
        );
    };
    if length > MAX_BODY {
        // Skip the body without holding it.
        let skipped = io::copy(&mut input.by_ref().take(length as u64), &mut io::sink());
        return match skipped {
            Ok(skipped) if skipped == length as u64 => Frame::Malformed(format!(
                "message of {length} bytes is larger than the {MAX_BODY} byte limit"
            )),
            _ => Frame::End(true),
        };
    }
    let mut body = Vec::new();
    match input.by_ref().take(length as u64).read_to_end(&mut body) {
        Ok(read) if read == length => Frame::Body(body),
        _ => Frame::End(true),
    }
}

/// Write one message with its header and flush.
pub fn write_frame(output: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message).map_err(io::Error::other)?;
    write!(output, "Content-Length: {}\r\n\r\n", body.len())?;
    output.write_all(&body)?;
    output.flush()
}

/// A JSON-RPC message, classified by shape.
#[derive(Debug, PartialEq)]
pub enum Message {
    /// Has `method` and `id`: wants exactly one response.
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    /// Has `method` and no `id`: must not be answered.
    Notification { method: String, params: Value },
    /// Has `id` and no `method`: the answer to a request this side sent.
    Response {
        id: Value,
        result: Option<Value>,
        error: Option<Value>,
    },
    /// Valid JSON that is none of the above. Carries the `id` if there was a
    /// usable one, so the error can be addressed.
    Invalid { id: Value, reason: String },
}

fn usable_id(id: &Value) -> bool {
    id.is_string() || id.is_number()
}

/// Classify a parsed JSON value. Never fails: anything unexpected is
/// `Message::Invalid`.
pub fn classify(value: Value) -> Message {
    let Value::Object(mut fields) = value else {
        // A batch (array) is not part of LSP; neither is a bare scalar.
        return Message::Invalid {
            id: Value::Null,
            reason: "a message must be a JSON object".to_owned(),
        };
    };
    let id = fields.remove("id");
    let method = fields.remove("method");
    let params = fields.remove("params").unwrap_or(Value::Null);
    match (method, id) {
        (Some(Value::String(method)), Some(id)) if usable_id(&id) => {
            Message::Request { id, method, params }
        }
        (Some(Value::String(_)), Some(id)) => Message::Invalid {
            id: Value::Null,
            reason: format!("request id must be a string or a number, not {id}"),
        },
        (Some(Value::String(method)), None) => Message::Notification { method, params },
        (Some(other), id) => Message::Invalid {
            id: id.filter(usable_id).unwrap_or(Value::Null),
            reason: format!("method must be a string, not {other}"),
        },
        (None, Some(id)) if usable_id(&id) || id.is_null() => Message::Response {
            id,
            result: fields.remove("result"),
            error: fields.remove("error"),
        },
        (None, _) => Message::Invalid {
            id: Value::Null,
            reason: "a message needs a method or an id".to_owned(),
        },
    }
}

/// Parse and classify one frame body.
pub fn parse(body: &[u8]) -> Result<Message, String> {
    serde_json::from_slice::<Value>(body)
        .map(classify)
        .map_err(|error| format!("invalid JSON: {error}"))
}

pub fn response(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn error(id: &Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

pub fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(body: &str) -> Vec<u8> {
        format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
    }

    #[test]
    fn reads_frames_one_after_another() {
        let mut bytes = frame(r#"{"jsonrpc":"2.0","id":1,"method":"a"}"#);
        bytes.extend(frame(r#"{"jsonrpc":"2.0","method":"b","params":[1]}"#));
        let mut input = Cursor::new(bytes);
        let Frame::Body(first) = read_frame(&mut input) else {
            panic!("first frame")
        };
        assert_eq!(
            parse(&first).unwrap(),
            Message::Request {
                id: json!(1),
                method: "a".into(),
                params: Value::Null
            }
        );
        let Frame::Body(second) = read_frame(&mut input) else {
            panic!("second frame")
        };
        assert_eq!(
            parse(&second).unwrap(),
            Message::Notification {
                method: "b".into(),
                params: json!([1])
            }
        );
        assert_eq!(read_frame(&mut input), Frame::End(false));
    }

    #[test]
    fn header_names_are_case_insensitive_and_other_headers_are_ignored() {
        let body = "{}";
        let bytes = format!(
            "content-type: application/vscode-jsonrpc; charset=utf-8\r\nCONTENT-LENGTH:  {} \r\n\r\n{body}",
            body.len()
        );
        assert_eq!(
            read_frame(&mut Cursor::new(bytes.into_bytes())),
            Frame::Body(b"{}".to_vec())
        );
        // A bare `\n` ends a header line too.
        let bytes = format!("Content-Length: {}\n\n{body}", body.len());
        assert_eq!(
            read_frame(&mut Cursor::new(bytes.into_bytes())),
            Frame::Body(b"{}".to_vec())
        );
    }

    #[test]
    fn a_message_without_a_length_is_malformed_and_the_next_one_is_read() {
        let mut bytes = b"X-Other: 1\r\n\r\n".to_vec();
        bytes.extend(frame("{}"));
        let mut input = Cursor::new(bytes);
        assert!(matches!(read_frame(&mut input), Frame::Malformed(_)));
        assert_eq!(read_frame(&mut input), Frame::Body(b"{}".to_vec()));
    }

    #[test]
    fn a_length_that_is_not_a_number_is_malformed() {
        for value in ["abc", "-1", "1e3", "", "99999999999999999999999999"] {
            let bytes = format!("Content-Length: {value}\r\n\r\n");
            let found = read_frame(&mut Cursor::new(bytes.into_bytes()));
            assert!(matches!(found, Frame::Malformed(_)), "{value}: {found:?}");
        }
    }

    #[test]
    fn a_body_over_the_limit_is_skipped_not_buffered() {
        // The header claims more than the limit and the input really is that
        // long; a reader that buffered it would be visible in the test's
        // memory, and one that did not skip it would misread what follows.
        struct Zeros(u64);
        impl Read for Zeros {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let count = (buffer.len() as u64).min(self.0) as usize;
                buffer[..count].fill(b' ');
                self.0 -= count as u64;
                Ok(count)
            }
        }
        let length = MAX_BODY as u64 + 1;
        let header = format!("Content-Length: {length}\r\n\r\n").into_bytes();
        let tail = frame("{}");
        let mut input = io::BufReader::new(
            Cursor::new(header)
                .chain(Zeros(length))
                .chain(Cursor::new(tail)),
        );
        assert!(matches!(read_frame(&mut input), Frame::Malformed(_)));
        assert_eq!(read_frame(&mut input), Frame::Body(b"{}".to_vec()));
    }

    #[test]
    fn input_that_ends_inside_a_message_is_the_end() {
        assert_eq!(
            read_frame(&mut Cursor::new(b"Content-Length: 10\r\n\r\n{}".to_vec())),
            Frame::End(true)
        );
        assert_eq!(
            read_frame(&mut Cursor::new(b"Content-Length: 10\r\n".to_vec())),
            Frame::End(true)
        );
        assert_eq!(read_frame(&mut Cursor::new(Vec::new())), Frame::End(false));
    }

    #[test]
    fn bytes_with_no_blank_line_do_not_grow_without_bound() {
        let noise = vec![b'x'; MAX_HEADER * 3];
        let mut input = Cursor::new(noise);
        assert!(matches!(read_frame(&mut input), Frame::Malformed(_)));
    }

    #[test]
    fn classifies_every_shape() {
        assert!(matches!(
            classify(json!({"id": "a", "method": "m"})),
            Message::Request { .. }
        ));
        assert!(matches!(
            classify(json!({"method": "m"})),
            Message::Notification { .. }
        ));
        assert!(matches!(
            classify(json!({"id": 3, "result": null})),
            Message::Response { .. }
        ));
        for bad in [
            json!([]),
            json!(1),
            json!("text"),
            json!(null),
            json!({}),
            json!({"method": 5}),
            json!({"method": "m", "id": {}}),
            json!({"method": "m", "id": null}),
            json!({"id": [1]}),
        ] {
            assert!(
                matches!(classify(bad.clone()), Message::Invalid { .. }),
                "{bad}"
            );
        }
    }

    #[test]
    fn written_frames_read_back() {
        let message = request(7, "x/y", json!({"text": "ünï\n"}));
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &message).unwrap();
        let Frame::Body(body) = read_frame(&mut Cursor::new(bytes)) else {
            panic!("frame")
        };
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), message);
    }

    /// xorshift64*, so the fuzz tests are the same on every run.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    #[test]
    fn random_bytes_are_read_to_the_end_without_holding_more_than_was_sent() {
        let pieces: [&[u8]; 12] = [
            b"Content-Length: ",
            b"content-length:",
            b"\r\n",
            b"\n",
            b"\r\n\r\n",
            b"7",
            b"99999999999",
            b"18446744073709551616",
            b"{\"jsonrpc\":\"2.0\"}",
            b": ",
            b"\x00\xff\xfe",
            b"Content-Type: x\r\n",
        ];
        let mut state = 0x1234_5678_9abc_def1u64;
        for _ in 0..4_000 {
            let mut input = Vec::new();
            for _ in 0..next(&mut state) % 24 {
                if next(&mut state).is_multiple_of(5) {
                    for _ in 0..next(&mut state) % 40 {
                        input.push(next(&mut state) as u8);
                    }
                } else {
                    input.extend_from_slice(pieces[(next(&mut state) % 12) as usize]);
                }
            }
            let mut cursor = Cursor::new(&input);
            // Every call consumes at least one byte or reports the end, so
            // the number of frames is bounded by the number of bytes.
            let mut frames = 0;
            loop {
                match read_frame(&mut cursor) {
                    Frame::End(_) => break,
                    Frame::Body(body) => {
                        assert!(body.len() <= input.len());
                        // Whatever it is, classifying it does not panic.
                        let _ = parse(&body);
                    }
                    Frame::Malformed(reason) => assert!(!reason.is_empty()),
                }
                frames += 1;
                assert!(frames <= input.len() + 1, "no progress on {input:?}");
            }
            assert_eq!(cursor.position() as usize, input.len(), "{input:?}");
        }
    }

    #[test]
    fn a_declared_length_far_beyond_the_input_is_not_allocated() {
        // 60 MB is under the limit, so the body is read; only 3 bytes exist.
        let input = b"Content-Length: 60000000\r\n\r\nabc".to_vec();
        assert_eq!(read_frame(&mut Cursor::new(input)), Frame::End(true));
        // Over the limit: skipped without being stored; the input ends in it.
        let input = b"Content-Length: 9000000000000\r\n\r\nabc".to_vec();
        assert_eq!(read_frame(&mut Cursor::new(input)), Frame::End(true));
    }
}
