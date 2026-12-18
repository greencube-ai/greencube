//! "Save to Google Docs / Slides": a document or deck GreenCube made, put in the person's own
//! Google Drive as a Google Doc or Slides (Hector, 16 Nov). The Word or PowerPoint file the app
//! already builds is uploaded and Google converts it. Only with the drive.file permission, which
//! reaches nothing but the files GreenCube itself creates.

const UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart&fields=id,webViewLink";

/// What a file becomes in Drive: (the uploaded file's type, the Google type it turns into).
pub fn kinds(kind: &str) -> Option<(&'static str, &'static str)> {
    match kind {
        "doc" => Some(("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "application/vnd.google-apps.document")),
        "slides" => Some(("application/vnd.openxmlformats-officedocument.presentationml.presentation", "application/vnd.google-apps.presentation")),
        _ => None,
    }
}

/// The name shown in Drive: the file name without its extension, never empty.
pub fn drive_name(filename: &str) -> String {
    let stem = filename.trim().rsplit_once('.').map_or(filename.trim(), |(stem, _)| stem).trim();
    if stem.is_empty() { "GreenCube".to_string() } else { stem.chars().take(200).collect() }
}

/// The upload body Drive reads: the file's name and Google type, then the file itself.
pub fn multipart_body(name: &str, source_type: &str, google_type: &str, bytes: &[u8], boundary: &str) -> Vec<u8> {
    let metadata = serde_json::json!({ "name": name, "mimeType": google_type }).to_string();
    let mut body = Vec::with_capacity(bytes.len() + metadata.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n").as_bytes());
    body.extend_from_slice(format!("--{boundary}\r\nContent-Type: {source_type}\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Uploads and converts; the link to open the new Google Doc or Slides.
pub fn upload(token: &str, filename: &str, kind: &str, bytes: &[u8]) -> Result<String, String> {
    let (source_type, google_type) = kinds(kind).ok_or_else(|| "Only documents and slides can go to Google Drive.".to_string())?;
    if bytes.is_empty() {
        return Err("There is nothing to save yet.".to_string());
    }
    let boundary = format!("greencube{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let body = multipart_body(&drive_name(filename), source_type, google_type, bytes, &boundary);
    let client = crate::browser::make_http_client(60)?;
    let response = client
        .post(UPLOAD_URL)
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, format!("multipart/related; boundary={boundary}"))
        .body(body)
        .send()
        .map_err(|e| format!("Could not reach Google Drive: {e}"))?;
    let status = response.status();
    let text = response.text().unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Google Drive did not take it ({}).", status.as_u16()));
    }
    let made: serde_json::Value = serde_json::from_str(&text).map_err(|_| "Google Drive answered in a way GreenCube could not read.".to_string())?;
    made["webViewLink"]
        .as_str()
        .map(str::to_string)
        .or_else(|| made["id"].as_str().map(|id| format!("https://docs.google.com/open?id={id}")))
        .ok_or_else(|| "Google Drive saved it but gave no link.".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_document_goes_up_as_a_google_doc_named_like_the_file() {
        assert_eq!(super::drive_name("Biology notes.docx"), "Biology notes");
        assert_eq!(super::drive_name(".pptx"), "GreenCube");
        assert_eq!(super::kinds("doc").unwrap().1, "application/vnd.google-apps.document");
        assert_eq!(super::kinds("slides").unwrap().1, "application/vnd.google-apps.presentation");
        assert!(super::kinds("exe").is_none());
        let body = super::multipart_body("Notes", "a/b", "application/vnd.google-apps.document", b"FILE", "XYZ");
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with("--XYZ\r\nContent-Type: application/json"));
        assert!(text.contains("\"mimeType\":\"application/vnd.google-apps.document\"") && text.contains("\"name\":\"Notes\""));
        assert!(text.contains("Content-Type: a/b\r\n\r\nFILE\r\n--XYZ--"));
    }
}
