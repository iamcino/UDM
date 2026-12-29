//! Why a download failed, in words for the person who reads it.
//!
//! The engine says it in English and with technical detail, which stays in the
//! log. Here each kind of failure has one line that says what is wrong and,
//! where there is something to do, what.

/// The engine's text in plain words. `tr` puts the words in the language of
/// the window. `None` when the text is not one of the engine's kinds.
pub fn plain(error: &str, tr: impl Fn(&str) -> String) -> Option<String> {
    if let Some(status) = http_status(error) {
        return Some(format!("{} (HTTP {status})", tr(for_status(status))));
    }
    if let Some(what) = error.strip_prefix("I/O error while accessing ") {
        return Some(format!("{}: {what}", tr("Cannot write the file")));
    }
    if let Some(what) = error.strip_prefix("destination already exists: ") {
        return Some(format!("{}: {what}", tr("There is already a file here")));
    }
    if let Some(what) = error.strip_prefix("database error: ") {
        return Some(format!(
            "{}: {what}",
            tr("Cannot save the list of downloads")
        ));
    }
    KINDS
        .iter()
        .find(|(start, _)| error.starts_with(start))
        .map(|(_, words)| tr(words))
        .or_else(|| {
            let cut = error.starts_with("segment ") && error.contains("ended early");
            cut.then(|| tr("The connection was cut before the file was complete"))
        })
}

const KINDS: [(&str, &str); 14] = [
    ("connection failed: ", "Cannot connect to the server"),
    (
        "DNS resolution failed ",
        "The address was not found. Check the link and your network",
    ),
    (
        "TLS error: ",
        "No secure connection. Check your network and the date of this PC",
    ),
    ("QUIC/HTTP3 error: ", "The connection was cut"),
    ("no data received for ", "The server stopped sending"),
    ("operation timed out ", "The server took too long to answer"),
    (
        "transfer stopped before ",
        "The connection was cut before the file was complete",
    ),
    (
        "the remote file changed ",
        "The file on the server has changed. Download it again",
    ),
    (
        "server ignored the Range ",
        "The server cannot go on from the middle. Download it again",
    ),
    (
        "invalid download response: ",
        "The server sent an answer UDM cannot use",
    ),
    (
        "the server encoded the body",
        "The server sent an answer UDM cannot use",
    ),
    (
        "checksum mismatch ",
        "The file is not the one its checksum names",
    ),
    (
        "partial file in use: ",
        "Another program is using the unfinished file",
    ),
    ("invalid URL: ", "This link is not valid"),
];

/// The status in "server returned HTTP 403 for ..." and its relatives.
fn http_status(error: &str) -> Option<u16> {
    let known = [
        "server returned HTTP ",
        "rate limited by the server",
        "the proxy wants a login",
    ];
    if !known.iter().any(|start| error.starts_with(start)) {
        return None;
    }
    let digits = error.split_once("HTTP ")?.1.get(..3)?;
    digits.parse().ok()
}

fn for_status(status: u16) -> &'static str {
    match status {
        401 => "The site wants a login. Add one in Settings > Connection > Sites",
        403 => "The site refuses this link. It may have expired or need a login",
        404 | 410 => "The file is no longer at this link",
        407 => "The proxy wants a login",
        429 => "The site wants fewer requests. Try again later",
        500..=599 => "The server has a problem. Try again later",
        _ => "The server refused the download",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::vi;
    use usagi::error::Error;

    fn both(error: &Error) -> (String, String) {
        let text = error.short();
        let english = plain(&text, str::to_string).unwrap_or_else(|| panic!("{text}"));
        let vietnamese = plain(&text, |key| vi(key).to_string()).unwrap();
        (english, vietnamese)
    }

    /// The real errors, so a change of the engine's words shows up here.
    #[test]
    fn every_common_failure_has_words_in_both_languages() {
        let status = |status| Error::HttpStatus {
            status,
            url: "https://example.com/a.zip".into(),
            retry_after: None,
        };
        let mut errors: Vec<Error> = [401, 403, 404, 407, 410, 418, 429, 500, 503]
            .into_iter()
            .map(status)
            .collect();
        errors.extend([
            Error::Connect("error sending request".into()),
            Error::Dns("example.com".into()),
            Error::Tls("bad certificate".into()),
            Error::Http3("http body: reset".into()),
            Error::Stall { secs: 30 },
            Error::Timeout { secs: 30 },
            Error::EndedEarly("segment 2 ended early (1 of 2 bytes)".into()),
            Error::Other("transfer stopped before the file was complete".into()),
            Error::RemoteChanged,
            Error::RangeIgnored,
            Error::InvalidResponse("malformed Content-Range".into()),
            Error::UnsupportedCoding,
            Error::ChecksumMismatch {
                algo: "sha256".into(),
                expected: "a".into(),
                actual: "b".into(),
            },
            Error::PartialInUse("a.part".into()),
            Error::InvalidUrl("empty host".into()),
            Error::Conflict("a.zip".into()),
            Error::Storage("no space".into()),
            Error::io("a.zip", std::io::ErrorKind::PermissionDenied.into()),
        ]);
        for error in &errors {
            let (english, vietnamese) = both(error);
            assert_ne!(english, vietnamese, "{error}");
            assert!(!english.contains("example.com/"), "{english}");
        }
        assert_eq!(
            both(&errors[2]).1,
            "Tệp không còn ở đường dẫn này nữa (HTTP 404)"
        );
        assert_eq!(plain("no network", str::to_string), None);
    }
}
