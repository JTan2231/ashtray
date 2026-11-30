use std::fmt::Write as _;
use std::io::Write as _;

use anstream::adapter::WinconBytes;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const MAX_WIDTH: u16 = 80;

pub fn write_wrapped(output: &mut String, mut line: &str, prefix: &str) {
    let indent = prefix.width();
    output.push_str(prefix);
    loop {
        let (head, tail) = split_line(line, usize::from(MAX_WIDTH) - indent);
        output.push_str(head);
        output.push('\n');
        if tail.is_empty() {
            break;
        }
        line = tail;
        output.extend(std::iter::repeat_n(' ', indent));
    }
}

fn split_line(line: &str, width: usize) -> (&str, &str) {
    let mut columns = 0;
    let mut space = None;
    let mut rest = line;
    while !rest.is_empty() {
        // The style parser emits only SGR sequences. They occupy no columns.
        if let Some(style) = rest.strip_prefix("\x1b[") {
            rest = style.split_once('m').unwrap().1;
            continue;
        }
        let index = line.len() - rest.len();
        let glyph = rest.graphemes(true).next().unwrap();
        rest = &rest[glyph.len()..];
        if glyph == " " && index > 0 {
            space = Some(index);
        }
        columns += glyph.width();
        if columns > width {
            if let Some(space) = space {
                return (&line[..space], &line[space + 1..]);
            }
            // If even the first cluster is too wide, its byte length is a safe
            // upper bound on the columns needed for a UTF-8 prefix.
            if index == 0 {
                let cut = (1..=width).rfind(|&i| glyph.is_char_boundary(i)).unwrap();
                return line.split_at(cut);
            }
            return line.split_at(index);
        }
    }
    (line, "")
}

fn printable(message: &str) -> String {
    let mut printable = String::with_capacity(message.len());
    for ch in message.chars() {
        if ch.is_control() && ch != '\n' {
            printable.extend(ch.escape_debug());
        } else {
            printable.push(ch);
        }
    }
    printable
}

fn wrap_lines(message: &str) -> String {
    let mut output = String::new();
    for line in message.split_terminator('\n') {
        write_wrapped(&mut output, line, "");
    }
    output
}

pub fn wrap_message(message: &str) -> String {
    wrap_lines(&printable(message))
}

pub fn exit_with_usage(err: &clap::Error) -> ! {
    let ansi = err.render().ansi().to_string();
    let mut message = String::new();
    for (style, text) in WinconBytes::new().extract_next(ansi.as_bytes()) {
        write!(message, "{style}{}{style:#}", printable(&text)).unwrap();
    }
    let wrapped = wrap_lines(&message);
    if err.use_stderr() {
        let _ = anstream::stderr().lock().write_all(wrapped.as_bytes());
    } else {
        let _ = anstream::stdout().lock().write_all(wrapped.as_bytes());
    }
    std::process::exit(err.exit_code());
}
