use std::fmt::Display;
pub mod from_extension;

use serde::{Deserialize, Serialize};

// Enum to represent different content types
#[derive(
    Debug,
    Default,
    PartialEq,
    Clone,
    Copy,
    Eq,
    Serialize,
    Deserialize,
    PartialOrd,
    Ord,
)]
pub enum ContentType {
    #[serde(rename = "app")]
    Application,
    #[serde(rename = "audio")]
    Audio,
    #[serde(rename = "font")]
    Font,
    #[serde(rename = "img")]
    Image,
    #[serde(rename = "msg")]
    Message,
    #[serde(rename = "model")]
    Model,
    #[serde(rename = "multipart")]
    Multipart,
    #[serde(rename = "txt")]
    Text,
    #[default]
    #[serde(rename = "ukn")]
    Unknown,
    #[serde(rename = "video")]
    Video,
}

impl ContentType {
    /* Description:
     *      Gets the content type from an accept header
     *
     * Steps:
     *      1. Split the accept header by "," and get the single entry.
     *      2. Split the single entry by "/" and get the main type.
     *      3. Ignore entries whose main type is "*": they accept
     *         anything and do not constrain the content type.
     *      4. Get the content type from the main type by From<&str> trait.
     *      5. If current_ct is None, set current_ct to the content type.
     *      6. If the current type is different from the first, return None
     */

    pub fn from_accept_header(value: &str) -> Option<ContentType> {
        let mut current_ct: Option<ContentType> = None;
        for svalue in value.split(',') {
            let Some((main_type, _)) = svalue.trim().split_once('/') else {
                continue;
            };
            // `*/*` accepts anything, so it does not constrain the type.
            if main_type == "*" {
                continue;
            }
            let content_type = ContentType::from(main_type);
            if current_ct.is_none() {
                current_ct = Some(content_type);
            } else if current_ct != Some(content_type) {
                // If the current type is different from the first, return None
                return None;
            }
        }

        if let Some(ct) = current_ct
            && matches!(ct, ContentType::Unknown)
        {
            return None;
        }
        current_ct
    }
}

impl Display for ContentType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl From<&str> for ContentType {
    fn from(s: &str) -> Self {
        match s {
            "application" => ContentType::Application,
            "audio" => ContentType::Audio,
            "font" => ContentType::Font,
            "image" => ContentType::Image,
            "message" => ContentType::Message,
            "model" => ContentType::Model,
            "multipart" => ContentType::Multipart,
            "text" => ContentType::Text,
            "video" => ContentType::Video,
            _ => ContentType::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_content_type() {
        let header_value = "text/html";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, Some(ContentType::Text));
    }

    #[test]
    fn test_same_content_types() {
        let header_value = "text/html, text/plain, text/css";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, Some(ContentType::Text));
    }

    #[test]
    fn test_mixed_content_types() {
        let header_value = "text/html, application/xhtml+xml, image/webp";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_content_types_with_quality() {
        let header_value = "application/xml;q=0.9, application/json;q=0.8";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, Some(ContentType::Application));
    }

    #[test]
    fn test_mixed_content_types_with_quality() {
        let header_value = "application/xml;q=0.9, image/webp;q=0.8";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_wildcard_type() {
        let header_value = "*/html, */xml;q=0.9";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_concrete_type_with_wildcard() {
        let header_value = "image/avif,image/jxl,image/webp,image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, Some(ContentType::Image));
    }

    #[test]
    fn test_wildcard_only() {
        let result = ContentType::from_accept_header("*/*");
        assert_eq!(result, None);
    }

    #[test]
    fn test_wildcard_does_not_mask_mixed_types() {
        let header_value = "text/html, image/webp, */*;q=0.5";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_empty_header() {
        let header_value = "";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_invalid_format() {
        let header_value = "text, invalid/type";
        let result = ContentType::from_accept_header(header_value);
        assert_eq!(result, None);
    }

    #[test]
    fn test_content_type_display() {
        let content_type = ContentType::from("application");
        assert_eq!(content_type.to_string(), "Application");

        let content_type = ContentType::from("audio");
        assert_eq!(content_type.to_string(), "Audio");

        let content_type = ContentType::from("font");
        assert_eq!(content_type.to_string(), "Font");

        let content_type = ContentType::from("image");
        assert_eq!(content_type.to_string(), "Image");

        let content_type = ContentType::from("message");
        assert_eq!(content_type.to_string(), "Message");

        let content_type = ContentType::from("model");
        assert_eq!(content_type.to_string(), "Model");

        let content_type = ContentType::from("multipart");
        assert_eq!(content_type.to_string(), "Multipart");

        let content_type = ContentType::from("text");
        assert_eq!(content_type.to_string(), "Text");

        let content_type = ContentType::from("video");
        assert_eq!(content_type.to_string(), "Video");

        let content_type = ContentType::from("unknown");
        assert_eq!(content_type.to_string(), "Unknown");

        let content_type = ContentType::from("");
        assert_eq!(content_type.to_string(), "Unknown");
    }
}
