// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The one request PixelR makes by itself: is there a newer version? No cookies,
//! and nothing in Windows' web cache. (From PixelPerch.)

use windows::Foundation::Uri;
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpStatusCode};
use windows::Win32::Foundation::E_FAIL;
use windows::core::{Error, HSTRING, Result};

const USER_AGENT: &str = "PixelR";
pub struct Net(HttpClient);

impl Net {
    pub fn new() -> Result<Net> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
        Ok(Net(client))
    }

    /// What lies there, or `None` where there is nothing. More than `most` bytes
    /// are an error: a server could otherwise send without end.
    pub fn bytes_up_to(&self, url: &str, most: u32) -> Result<Option<Vec<u8>>> {
        // Only the headers first: the body is read below, a piece at a time.
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        let code = resp.StatusCode()?;
        if code == HttpStatusCode::NotFound {
            return Ok(None);
        }
        if !resp.IsSuccessStatusCode()? {
            // Busy, or it wants us to wait: that says nothing about a newer version.
            return Err(Error::new(E_FAIL, format!("the server answers {}", code.0)));
        }
        // Refused before reading, when the server says how long it is.
        let said = resp.Content()?.Headers()?.ContentLength().ok().and_then(|n| n.Value().ok());
        if said.is_some_and(|n| n > u64::from(most)) {
            return Err(too_long());
        }
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        read_capped(
            || {
                let n = reader.LoadAsync(PIECE)?.join()?;
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            most,
        )
        .map(Some)
    }
}

fn too_long() -> Error {
    Error::new(E_FAIL, "the answer is too long")
}

/// How much of an answer is read at a time.
const PIECE: u32 = 64 * 1024;

/// The pieces `next` gives until an empty one. It ends as soon as they come to
/// more than `most` bytes: the rest is never read.
fn read_capped(mut next: impl FnMut() -> Result<Vec<u8>>, most: u32) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let piece = next()?;
        if piece.is_empty() {
            return Ok(out);
        }
        out.extend_from_slice(&piece);
        if out.len() > most as usize {
            return Err(too_long());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_too_long_is_given_up_without_reading_the_rest() {
        let mut asked = 0;
        let got = read_capped(
            || {
                asked += 1;
                Ok(vec![7u8; 4])
            },
            10,
        );
        assert!(got.is_err());
        assert_eq!(asked, 3, "stopped at the chunk that went over");
        let mut parts = vec![vec![1u8, 2], vec![3], vec![]].into_iter();
        assert_eq!(read_capped(|| Ok(parts.next().unwrap_or_default()), 3).unwrap(), [1, 2, 3], "exactly the most is fine");
    }
}
