//! The command as it is run: arguments in, standard output and an exit code out.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Value, json};

const SAMPLE_TEXT: &str = "jfghjghjghfkghjkghj";
const COMPLEX_TEXT: &str = "https://qr-code-styling.com";

/// What `--format json` prints for `qr_sample.png`, as in the README.
const SAMPLE_JSON: &str = concat!(
    r#"[{"version":2,"error_correction_level":"M","mask":6,"modes":["Byte"],"#,
    r#""ecis":["unknown"],"symbology":{"code":"Q","modifier":"1","ai_flag":"None"},"#,
    r#""text":"jfghjghjghfkghjkghj"}]"#,
    "\n"
);

/// The same with `--binary`.
const SAMPLE_BINARY_JSON: &str = concat!(
    r#"[{"version":2,"error_correction_level":"M","mask":6,"modes":["Byte"],"#,
    r#""ecis":["unknown"],"symbology":{"code":"Q","modifier":"1","ai_flag":"None"},"#,
    r#""bytes_b64":"amZnaGpnaGpnaGZrZ2hqa2doag=="}]"#,
    "\n"
);

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rxing-reader/tests/fixtures")
        .join(name)
}

/// What a run printed and how it ended.
struct Run {
    stdout: String,
    stderr: String,
    code: Option<i32>,
}

fn run<S: AsRef<OsStr>>(arguments: impl IntoIterator<Item = S>) -> Run {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_rxing-cli"))
        .args(arguments)
        .output()
        .expect("run rxing-cli");
    Run {
        stdout: String::from_utf8(stdout).expect("standard output is UTF-8"),
        stderr: String::from_utf8(stderr).expect("standard error is UTF-8"),
        code: status.code(),
    }
}

impl Run {
    /// The output of a run that succeeded and wrote no diagnostics.
    fn success(self) -> String {
        assert_eq!(self.code, Some(0), "stderr: {}", self.stderr);
        assert_eq!(self.stderr, "");
        self.stdout
    }

    /// The message of a run that failed with an error.
    fn error(self) -> String {
        assert_eq!(self.code, Some(2), "stdout: {}", self.stdout);
        assert_eq!(self.stdout, "", "an error prints no result");
        self.stderr
    }

    fn json(self) -> Vec<Value> {
        let stdout = self.success();
        assert!(stdout.ends_with('\n') && stdout.is_ascii(), "{stdout}");
        serde_json::from_str(&stdout).expect("standard output is a JSON array")
    }
}

/// Writes a white image without a symbol and returns its path.
fn blank_image(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    image::GrayImage::from_pixel(96, 64, image::Luma([255]))
        .save(&path)
        .expect("write the blank image");
    path
}

/// Serves one HTTP request with `status` and `body`, and returns the address to ask.
fn serve_once(status: &'static str, body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
    let address = listener.local_addr().expect("the address of the port");
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => request.extend_from_slice(&buffer[..read]),
            }
        }
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        // the client may hang up as soon as it has what it wants
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    });
    format!("http://{address}/qr.png")
}

#[test]
fn text_is_the_default_and_prints_the_content() {
    let sample = fixture("qr_sample.png");
    assert_eq!(run([&sample]).success(), format!("{SAMPLE_TEXT}\n"));
    let explicit = run([
        OsStr::new("--format"),
        OsStr::new("text"),
        sample.as_os_str(),
    ]);
    assert_eq!(explicit.success(), format!("{SAMPLE_TEXT}\n"));
}

#[test]
fn text_prints_one_symbol_of_several() {
    let stdout = run([fixture("qr_two_codes.png")]).success();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    assert!([SAMPLE_TEXT, COMPLEX_TEXT].contains(&lines[0]), "{stdout}");
}

#[test]
fn text_without_a_symbol_exits_with_1() {
    let found = run([blank_image("blank-text.png")]);
    assert_eq!(found.code, Some(1));
    assert_eq!(found.stdout, "");
    assert_eq!(found.stderr, "");
}

#[test]
fn json_prints_every_symbol_with_how_it_was_encoded() {
    let sample = fixture("qr_sample.png");
    let stdout = run([
        OsStr::new("--format"),
        OsStr::new("json"),
        sample.as_os_str(),
    ])
    .success();
    assert_eq!(stdout, SAMPLE_JSON);

    let two = fixture("qr_two_codes.png");
    let symbols = run([OsStr::new("--format"), OsStr::new("json"), two.as_os_str()]).json();
    let mut texts: Vec<&str> = symbols
        .iter()
        .map(|symbol| symbol["text"].as_str().expect("a text"))
        .collect();
    texts.sort_unstable();
    assert_eq!(texts, [COMPLEX_TEXT, SAMPLE_TEXT]);
    for symbol in &symbols {
        // a parsed object lists its keys in alphabetical order
        let fields: Vec<&str> = symbol
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            fields,
            [
                "ecis",
                "error_correction_level",
                "mask",
                "modes",
                "symbology",
                "text",
                "version"
            ]
        );
        assert_eq!(symbol["modes"], json!(["Byte"]));
        assert_eq!(
            symbol["symbology"],
            json!({"code": "Q", "modifier": "1", "ai_flag": "None"})
        );
    }
}

#[test]
fn json_without_a_symbol_is_an_empty_array() {
    let blank = blank_image("blank-json.png");
    let stdout = run([
        OsStr::new("--format"),
        OsStr::new("json"),
        blank.as_os_str(),
    ])
    .success();
    assert_eq!(stdout, "[]\n");
    let binary = run([
        OsStr::new("--format"),
        OsStr::new("json"),
        OsStr::new("--binary"),
        blank.as_os_str(),
    ]);
    assert_eq!(binary.success(), "[]\n");
}

#[test]
fn binary_json_carries_the_content_as_base64() {
    let sample = fixture("qr_sample.png");
    let stdout = run([
        OsStr::new("--format"),
        OsStr::new("json"),
        OsStr::new("--binary"),
        sample.as_os_str(),
    ])
    .success();
    assert_eq!(stdout, SAMPLE_BINARY_JSON);
    // the option may come after the image
    let stdout = run([
        sample.as_os_str(),
        OsStr::new("--binary"),
        OsStr::new("--format=json"),
    ])
    .success();
    assert_eq!(stdout, SAMPLE_BINARY_JSON);
}

#[test]
fn text_and_binary_json_hold_the_same_bytes() {
    for name in [
        "fountain_binary_real.png",
        "qr_three_codes.png",
        "qr_numeric.png",
    ] {
        let image = fixture(name);
        let text = run([
            OsStr::new("--format"),
            OsStr::new("json"),
            image.as_os_str(),
        ])
        .json();
        let binary = run([
            OsStr::new("--format"),
            OsStr::new("json"),
            OsStr::new("--binary"),
            image.as_os_str(),
        ])
        .json();
        assert!(!text.is_empty(), "{name} holds a symbol");
        assert_eq!(text.len(), binary.len(), "{name}");

        for (with_text, with_bytes) in text.iter().zip(&binary) {
            assert!(with_text.get("bytes_b64").is_none() && with_bytes.get("text").is_none());
            let bytes = BASE64
                .decode(with_bytes["bytes_b64"].as_str().expect("base64"))
                .expect("valid base64");
            let content = with_text["text"].as_str().expect("a text");
            match std::str::from_utf8(&bytes) {
                Ok(utf8) => assert_eq!(content, utf8, "{name}"),
                // bytes that are no UTF-8 come as the characters of their numbers
                Err(_) => {
                    let characters: Vec<u32> = content.chars().map(u32::from).collect();
                    let numbers: Vec<u32> = bytes.iter().copied().map(u32::from).collect();
                    assert_eq!(characters, numbers, "{name}");
                }
            }

            // apart from the content, the two are the same
            let without_content = |symbol: &Value| {
                let mut symbol = symbol.clone();
                let fields = symbol.as_object_mut().expect("an object");
                fields.remove("text");
                fields.remove("bytes_b64");
                symbol
            };
            assert_eq!(without_content(with_text), without_content(with_bytes));
        }
    }
}

#[test]
fn binary_needs_json() {
    let sample = fixture("qr_sample.png");
    for arguments in [
        vec![OsStr::new("--binary"), sample.as_os_str()],
        vec![
            OsStr::new("--format"),
            OsStr::new("text"),
            OsStr::new("--binary"),
            sample.as_os_str(),
        ],
    ] {
        let stderr = run(arguments).error();
        assert_eq!(stderr, "error: --binary is only valid with --format json\n");
    }
}

#[test]
fn files_that_cannot_be_read_are_errors() {
    let missing = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-such-image.png");
    let stderr = run([&missing]).error();
    assert!(
        stderr.starts_with(&format!("error: failed to read file {}", missing.display())),
        "{stderr}"
    );

    let not_an_image = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    for format in ["text", "json"] {
        let stderr = run([
            OsStr::new("--format"),
            OsStr::new(format),
            not_an_image.as_os_str(),
        ])
        .error();
        assert!(
            stderr.starts_with(&format!(
                "error: failed to decode image from {}",
                not_an_image.display()
            )),
            "{stderr}"
        );
    }

    let truncated = Path::new(env!("CARGO_TARGET_TMPDIR")).join("truncated.png");
    let whole = std::fs::read(fixture("qr_sample.png")).expect("read the fixture");
    std::fs::write(&truncated, &whole[..whole.len() / 2]).expect("write the truncated image");
    let stderr = run([&truncated]).error();
    assert!(stderr.contains("image decode failed"), "{stderr}");
}

#[test]
fn bad_arguments_are_errors() {
    let nothing: [&OsStr; 0] = [];
    let stderr = run(nothing).error();
    assert!(stderr.contains("Usage: rxing-cli"), "{stderr}");

    let sample = fixture("qr_sample.png");
    let stderr = run([
        OsStr::new("--format"),
        OsStr::new("xml"),
        sample.as_os_str(),
    ])
    .error();
    assert!(stderr.contains("invalid value 'xml'"), "{stderr}");

    let stderr = run([OsStr::new("--try-harder"), sample.as_os_str()]).error();
    assert!(stderr.contains("--try-harder"), "{stderr}");

    let stderr = run([&sample, &sample]).error();
    assert!(stderr.contains("unexpected argument"), "{stderr}");
}

#[test]
fn help_and_version_are_printed() {
    let help = run(["--help"]).success();
    assert!(help.contains("Usage: rxing-cli"), "{help}");
    for option in ["--format", "--binary"] {
        assert!(help.contains(option), "{help}");
    }
    let version = run(["--version"]).success();
    assert_eq!(
        version,
        format!("rxing-cli {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn images_are_fetched_over_http() {
    let image = std::fs::read(fixture("qr_sample.png")).expect("read the fixture");
    let url = serve_once("200 OK", image.clone());
    assert_eq!(run([&url]).success(), format!("{SAMPLE_TEXT}\n"));

    let url = serve_once("200 OK", image);
    assert_eq!(run(["--format", "json", &url]).success(), SAMPLE_JSON);
}

#[test]
fn http_failures_are_errors() {
    let url = serve_once("404 Not Found", b"nothing here".to_vec());
    let stderr = run([&url]).error();
    assert!(
        stderr.starts_with(&format!("error: HTTP request failed for {url}")),
        "{stderr}"
    );

    let url = serve_once("200 OK", b"<html>not an image</html>".to_vec());
    let stderr = run([&url]).error();
    assert!(
        stderr.starts_with(&format!("error: failed to decode image from {url}")),
        "{stderr}"
    );

    // nothing listens on a port that was just given back
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free local port")
        .port();
    let url = format!("http://127.0.0.1:{port}/qr.png");
    let stderr = run([&url]).error();
    assert!(
        stderr.starts_with(&format!("error: HTTP request failed for {url}")),
        "{stderr}"
    );
}
