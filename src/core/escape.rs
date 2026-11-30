// SPDX-License-Identifier: GPL-3.0-or-later
//! Exec-line escaping. Two layers: exec quoting (`quote_arg`/`build_exec`), then
//! string-value escaping (`escape_value`) applied by the caller when writing the file.
use super::error::{CoreError, Result};

pub fn escape_value(s: &str) -> Result<String> {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => return Err(CoreError::Invalid("control character".into())),
            c => out.push(c),
        }
    }
    Ok(out)
}

pub fn quote_arg(arg: &str) -> Result<String> {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for c in arg.chars() {
        match c {
            c if c.is_control() => return Err(CoreError::Invalid("control character".into())),
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(out)
}

pub fn build_exec(program: &str, args: &[&str]) -> Result<String> {
    // COSMIC expands `%` codes in the program too, so it must not contain one.
    let bare = !program.is_empty()
        && program
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c));
    if program.contains(['%', '=']) || !(bare || program.starts_with('/')) {
        return Err(CoreError::UnsafePath(program.to_string()));
    }
    let mut parts = vec![quote_arg(program)?];
    for a in args {
        // COSMIC's launcher drops empty args, which would shift argv.
        if a.is_empty() {
            return Err(CoreError::Invalid("empty argument".into()));
        }
        parts.push(quote_arg(a)?);
    }
    Ok(parts.join(" "))
}

#[cfg(test)] // the parser unescapes values; only tests feed raw file text
fn unescape_value(raw: &str) -> Result<String> {
    let bad = || CoreError::Invalid("bad escape in value".into());
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next().ok_or_else(bad)? {
            's' => ' ',
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '\\' => '\\',
            _ => return Err(bad()),
        });
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn split_exec(raw_value: &str) -> Result<Vec<String>> {
    split_exec_unescaped(&unescape_value(raw_value)?)
}

/// Splits an Exec value whose string-value escapes are already resolved (e.g. by the parser).
pub(crate) fn split_exec_unescaped(value: &str) -> Result<Vec<String>> {
    let bad = |m: &str| CoreError::Invalid(m.to_string());
    let mut args = Vec::new();
    let mut cur = String::new();
    let (mut in_arg, mut in_quote) = (false, false);
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' if !in_quote => {
                if in_arg {
                    args.push(std::mem::take(&mut cur));
                    in_arg = false;
                }
            }
            '"' => {
                in_quote = !in_quote;
                in_arg = true;
            }
            '\\' if in_quote => match chars.next() {
                Some(n @ ('"' | '`' | '$' | '\\')) => cur.push(n),
                _ => return Err(bad("bad quote escape")),
            },
            _ if !in_quote => return Err(bad("unquoted character")),
            '%' => match chars.next() {
                Some('%') => {
                    cur.push('%');
                    in_arg = true;
                }
                _ => return Err(bad("unescaped %")),
            },
            c => {
                cur.push(c);
                in_arg = true;
            }
        }
    }
    if in_quote {
        return Err(bad("unclosed quote"));
    }
    if in_arg {
        args.push(cur);
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use freedesktop_desktop_entry::DesktopEntry;

    #[test]
    fn roundtrip_hostile_args() {
        let cases = [
            "a b",
            "it's",
            "say \"hi\"",
            "$(rm -rf ~)",
            "`id`",
            "a;b|c&d",
            "back\\slash",
            "100%",
            "%f",
            "ü ñ 中",
        ];
        for s in cases {
            let exec = build_exec("/opt/x y/app", &[s]).unwrap();
            let value = escape_value(&exec).unwrap();
            let expected = vec!["/opt/x y/app".to_string(), s.to_string()];
            assert_eq!(split_exec(&value).unwrap(), expected, "case {s:?}");

            let text = format!("[Desktop Entry]\nType=Application\nName=x\nExec={value}\n");
            let entry = DesktopEntry::from_str("x.desktop", &text, None::<&[&str]>).unwrap();
            assert_eq!(entry.exec(), Some(exec.as_str()), "fde case {s:?}");
        }
    }

    #[test]
    fn backslash_becomes_four() {
        let v = escape_value(&build_exec("/a", &["b\\c"]).unwrap()).unwrap();
        assert!(v.contains("b\\\\\\\\c"), "{v}");
    }

    #[test]
    fn bare_program_name_ok() {
        assert_eq!(build_exec("firefox", &[]).unwrap(), "\"firefox\"");
    }

    #[test]
    fn rejects_newline_in_arg() {
        assert!(matches!(quote_arg("a\nb"), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn rejects_tab_in_arg() {
        assert!(matches!(quote_arg("tab\there"), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn rejects_percent_in_program() {
        assert!(matches!(
            build_exec("/opt/%f", &[]),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn rejects_relative_program_with_slash() {
        assert!(matches!(
            build_exec("bin/x", &[]),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn escape_value_backslash() {
        assert_eq!(escape_value("a\\b").unwrap(), "a\\\\b");
    }

    #[test]
    fn escape_value_whitespace_and_control() {
        assert_eq!(escape_value("a\n\t\r").unwrap(), "a\\n\\t\\r");
        assert!(matches!(escape_value("a\u{1}"), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn rejects_empty_arg() {
        assert!(matches!(
            build_exec("/a", &[""]),
            Err(CoreError::Invalid(_))
        ));
    }

    #[test]
    fn rejects_equals_in_program() {
        assert!(matches!(
            build_exec("/opt/a=b/app", &[]),
            Err(CoreError::UnsafePath(_))
        ));
    }

    #[test]
    fn split_exec_rejects_unquoted_token() {
        for raw in ["a \"b\"", "\"a\"\tb", "'a'"] {
            assert!(
                matches!(split_exec(raw), Err(CoreError::Invalid(_))),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn split_exec_unclosed_quote_is_err() {
        assert!(matches!(split_exec("\"abc"), Err(CoreError::Invalid(_))));
    }
}
