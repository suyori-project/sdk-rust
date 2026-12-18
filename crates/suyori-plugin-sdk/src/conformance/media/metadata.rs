//! Validate transport metadata without dereferencing session-scoped URLs.
use std::collections::{HashMap, HashSet};

use http::{HeaderName, HeaderValue, Uri};
use suyori_contracts::suyori::common::v1::DeliveryMode;
use suyori_contracts::suyori::plugin::v1::{
    MediaStreamDescriptor, StartTransformSessionResponse, TransformCapabilities, TrickplaySheet,
};

use super::{SdkError, invalid};

fn valid_url(value: &str) -> bool {
    value.parse::<Uri>().is_ok_and(|uri| {
        matches!(uri.scheme_str(), Some("http" | "https"))
            && uri
                .authority()
                .is_some_and(|host| !host.host().is_empty() && !host.as_str().contains('@'))
            && !value.contains('#')
    })
}

pub(super) fn check_stream(
    url: &str,
    headers: &HashMap<String, String, impl std::hash::BuildHasher>,
    method: &str,
) -> Result<(), SdkError> {
    if !valid_url(url) {
        return Err(invalid(&format!(
            "{method} requires an absolute HTTP(S) stream URL"
        )));
    }
    let mut seen = HashSet::new();
    if headers.iter().any(|(name, value)| {
        HeaderName::try_from(name.as_str()).is_err()
            || HeaderValue::try_from(value.as_str()).is_err()
            || !seen.insert(name.to_ascii_lowercase())
    }) {
        return Err(invalid(&format!(
            "{method} contains invalid or duplicate HTTP headers"
        )));
    }
    Ok(())
}

pub(super) fn check_sheet(sheet: &TrickplaySheet) -> Result<(), SdkError> {
    if [
        sheet.interval_seconds,
        sheet.tile_width,
        sheet.tile_height,
        sheet.columns,
        sheet.rows,
    ]
    .contains(&0)
        || sheet.sprite_urls.is_empty()
        || sheet.sprite_urls.iter().any(|url| !valid_url(url))
        || sheet.vtt_url.as_deref().is_some_and(|url| !valid_url(url))
    {
        return Err(invalid(
            "invalid trickplay dimensions, interval or asset URLs",
        ));
    }
    Ok(())
}

pub(super) fn check_session(
    session: &StartTransformSessionResponse,
    caps: &TransformCapabilities,
    source: &MediaStreamDescriptor,
) -> Result<(), SdkError> {
    use DeliveryMode::*;
    if session.transform_session_id.trim().is_empty()
        || !matches!(
            session.active_mode.as_known(),
            Some(
                DELIVERY_MODE_LOSSLESS_REMUX
                    | DELIVERY_MODE_AUDIO_TRANSCODE
                    | DELIVERY_MODE_VIDEO_TRANSCODE
            )
        )
        || !caps.supported_modes.contains(&session.active_mode)
    {
        return Err(invalid(
            "StartTransformSession requires a session ID and advertised transform mode",
        ));
    }
    check_stream(
        &session.playlist_or_stream_url,
        &session.headers,
        "StartTransformSession",
    )?;
    if let Some(output) = session.output_stream.as_option()
        && (output.session_id != session.transform_session_id
            || output.delivery_mode != session.active_mode
            || output.stream_url != session.playlist_or_stream_url
            || output.required_headers != session.headers)
    {
        return Err(invalid(
            "output_stream disagrees with the transform session",
        ));
    }
    for (name, value) in &source.required_headers {
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "authorization" | "proxy-authorization" | "cookie" | "x-api-key"
        ) && !value.is_empty()
            && session.headers.values().any(|v| v == value)
        {
            return Err(invalid("StartTransformSession echoed an input credential"));
        }
    }

    let mut tracks = HashSet::new();
    for track in &session.embedded_subtitles {
        if track.track_id.trim().is_empty()
            || !tracks.insert(&track.track_id)
            || track.format.trim().is_empty()
            || track.url.as_deref().is_some_and(|url| !valid_url(url))
            || track.font_urls.iter().any(|url| !valid_url(url))
        {
            return Err(invalid(
                "invalid embedded subtitle ID, format or attachment URL",
            ));
        }
    }
    for chapter in &session.chapters {
        if !chapter.start_seconds.is_finite()
            || !chapter.end_seconds.is_finite()
            || chapter.start_seconds < 0.0
            || chapter.start_seconds >= chapter.end_seconds
        {
            return Err(invalid("invalid chapter time range"));
        }
    }
    if let Some(sheet) = session.trickplay.as_option() {
        check_sheet(sheet)?;
    }
    Ok(())
}
