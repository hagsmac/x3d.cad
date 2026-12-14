//! # wf — a well-formedness witness, because my own emitter shipped invalid XML
//!
//! Measured 2026-12-11: the first `out/bridge.x3d` was *not well-formed*. Two
//! `MetadataString` elements were written without their closing `/>`, and one
//! comment carried an em dash. The bridge's own `emit-parse` claim said the loop
//! was closed, because **the same lenient reader wrote and read it**: the reader
//! tolerates exactly the mistakes the writer makes.
//!
//! That is a class of bug, not an incident, so it gets a witness that is not the
//! writer: a strict, independent check run over the emitted bytes.
//!
//! What this is not: a schema validator. It does not know what `IndexedFaceSet`
//! requires. It knows only that the document is a tree. X3D validity still needs
//! an X3D validator, and that is stated as a limitation rather than implied.

/// Why a document is not well-formed. Line/column are 1-based.
#[derive(Clone, Debug)]
pub struct Defect {
    pub line: usize,
    pub column: usize,
    pub what: String,
}

impl std::fmt::Display for Defect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}, col {}: {}", self.line, self.column, self.what)
    }
}

/// A minimal strict XML tree check. Deliberately boring and independent of
/// quick-xml, which is the reader the emitter is *not* supposed to be graded by.
pub fn check(text: &str) -> Result<usize, Vec<Defect>> {
    let mut stack: Vec<(String, usize, usize)> = Vec::new();
    let mut defects = Vec::new();
    let mut elements = 0usize;
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    let (mut line, mut col) = (1usize, 1usize);

    let advance = |ch: char, line: &mut usize, col: &mut usize| {
        if ch == '\n' {
            *line += 1;
            *col = 1;
        } else {
            *col += 1;
        }
    };

    while i < bytes.len() {
        let ch = bytes[i];
        if ch != '<' {
            // text content: reject a raw '&' that is not a reference, and a bare '<'
            if ch == '&' && !starts_reference(&bytes[i..]) {
                defects.push(Defect { line, column: col, what: "bare '&' in text".into() });
            }
            advance(ch, &mut line, &mut col);
            i += 1;
            continue;
        }
        // comment?
        if bytes[i..].starts_with(&['<', '!', '-', '-']) {
            let start = (line, col);
            let mut j = i + 4;
            let mut closed = false;
            while j + 2 < bytes.len() {
                if bytes[j..].starts_with(&['-', '-', '>']) {
                    closed = true;
                    break;
                }
                j += 1;
            }
            if !closed {
                defects.push(Defect {
                    line: start.0,
                    column: start.1,
                    what: "unterminated comment".into(),
                });
                break;
            }
            // '--' is illegal inside a comment
            for k in i + 4..j {
                if bytes[k] == '-' && bytes[k + 1] == '-' {
                    defects.push(Defect {
                        line: start.0,
                        column: start.1,
                        what: "'--' inside a comment (XML forbids it)".into(),
                    });
                    break;
                }
            }
            while i <= j + 2 {
                advance(bytes[i], &mut line, &mut col);
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(&['<', '?']) {
            while i < bytes.len() && !bytes[i..].starts_with(&['?', '>']) {
                advance(bytes[i], &mut line, &mut col);
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i..].starts_with(&['<', '!']) {
            while i < bytes.len() && bytes[i] != '>' {
                advance(bytes[i], &mut line, &mut col);
                i += 1;
            }
            i += 1;
            continue;
        }
        // element
        let start = (line, col);
        let closing = bytes[i + 1] == '/';
        let name_start = i + if closing { 2 } else { 1 };
        let mut j = name_start;
        while j < bytes.len() && !bytes[j].is_whitespace() && bytes[j] != '>' && bytes[j] != '/' {
            j += 1;
        }
        let name: String = bytes[name_start..j].iter().collect();
        if name.is_empty() {
            defects.push(Defect { line: start.0, column: start.1, what: "'<' with no name".into() });
            i += 1;
            continue;
        }
        // scan to the end of this tag
        let mut k = j;
        let mut self_closing = false;
        let mut end = None;
        while k < bytes.len() {
            if bytes[k] == '>' {
                self_closing = bytes[k - 1] == '/';
                end = Some(k);
                break;
            }
            k += 1;
        }
        let Some(end) = end else {
            defects.push(Defect {
                line: start.0,
                column: start.1,
                what: format!("unterminated tag <{name}>"),
            });
            break;
        };
        if closing {
            match stack.pop() {
                Some((open, l, c)) => {
                    if open != name {
                        defects.push(Defect {
                            line: start.0,
                            column: start.1,
                            what: format!("</{name}> closes <{open}> opened at line {l}, col {c}"),
                        });
                    }
                }
                None => defects.push(Defect {
                    line: start.0,
                    column: start.1,
                    what: format!("</{name}> with nothing open"),
                }),
            }
        } else {
            elements += 1;
            if !self_closing {
                stack.push((name, start.0, start.1));
            }
        }
        while i <= end {
            advance(bytes[i], &mut line, &mut col);
            i += 1;
        }
    }
    for (name, l, c) in stack {
        defects.push(Defect { line: l, column: c, what: format!("<{name}> never closed") });
    }
    if defects.is_empty() { Ok(elements) } else { Err(defects) }
}

fn starts_reference(b: &[char]) -> bool {
    if b.len() < 2 {
        return false;
    }
    let two: String = b.iter().take(2).collect();
    two == "&#" || b.iter().take(2).collect::<String>() == "&a" || b.iter().take(2).collect::<String>() == "&l"
        || b.iter().take(2).collect::<String>() == "&g" || b.iter().take(2).collect::<String>() == "&q"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_good_document() {
        assert!(check("<a x='1'><b/></a>").is_ok());
    }

    #[test]
    fn rejects_an_unclosed_tag() {
        let e = check("<a><b></a>").unwrap_err();
        assert!(format!("{:?}", e).contains("closes"));
    }

    #[test]
    fn rejects_a_double_dash_in_a_comment() {
        let e = check("<a><!-- x -- y --></a>").unwrap_err();
        assert!(format!("{:?}", e).contains("'--'"));
    }

    #[test]
    fn rejects_a_self_closing_tag_missing_its_slash() {
        // the exact bug shipped on 2026-12-11: value='...' with no '/>'
        let e = check("<a><b value='1'</a>").unwrap_err();
        assert!(!e.is_empty());
    }
}

/// A self-check on the witness itself: a **control that must fail**.
///
/// A well-formedness check that never reports a defect is indistinguishable from
/// no check at all, so the bridge runs its own reader over the first broken
/// scene it ever produced and refuses to trust itself if the reader says `Ok`.
pub fn self_test() -> (bool, String) {
    let known_bad = "<X3D><Scene><MetadataString name='a' value='1'</Scene></X3D>";
    match check(known_bad) {
        Ok(_) => (false, "CONTROL FAILED: the reader accepted a document with an unterminated tag".into()),
        Err(d) => (true, format!("control ok: rejected the known-bad scene ({})", d[0])),
    }
}
