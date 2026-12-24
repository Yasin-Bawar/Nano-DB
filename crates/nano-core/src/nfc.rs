//! Card readers.
//!
//! A reader is one of two quite different devices wearing the same name.
//!
//! Some pretend to be a keyboard: tap a card and they type its number into
//! whatever field has the cursor. Those need nothing from this module, and
//! nothing from the shop -- they work in any program, which is why the card
//! field accepts typing in the first place.
//!
//! The rest speak PC/SC, the smart-card interface built into Windows. They
//! type nothing at all. A program has to ask Windows which readers are
//! attached, pick one, and ask it for the card -- which is why a shop with
//! such a reader was tapping cards at a field that never filled in, and why
//! the settings page now has a reader to choose.
//!
//! Windows only, deliberately. The implementation links `winscard.dll`, which
//! is part of the operating system, so a shop installs no driver. Elsewhere
//! this compiles to a stub that reports no readers, which keeps the Linux test
//! runner free of pcsclite and lets the rest of the program be written as if
//! readers always existed.

use crate::error::{ApiError, ApiResult};

/// The card's own serial, as a reader hands it over.
///
/// `FF CA 00 00 00` is the one command every contactless PC/SC reader
/// understands: "give me the uid of the card on the antenna". It is answered
/// by the reader itself rather than by the card, so it works with blank cards,
/// transit cards, bank cards and anything else held near it -- and it reads
/// only the serial, never the card's contents.
#[cfg(windows)]
const GET_UID: [u8; 5] = [0xFF, 0xCA, 0x00, 0x00, 0x00];

#[cfg(windows)]
mod imp {
    use super::*;
    use pcsc::{Context, Protocols, Scope, ShareMode};

    fn ctx() -> ApiResult<Context> {
        Context::establish(Scope::User).map_err(|e| match e {
            // Windows starts this service on demand and stops it when nothing
            // has asked for a while, so this is the ordinary state of a
            // computer with no reader plugged in -- not a fault to report as
            // one.
            pcsc::Error::NoService => ApiError::new("NFC_UNAVAILABLE", "خدمات کارت‌خوان ویندوز در حال اجرا نیست"),
            e => ApiError::new("NFC_UNAVAILABLE", format!("دسترسی به کارت‌خوان ممکن نشد: {e}")),
        })
    }

    pub fn readers() -> ApiResult<Vec<String>> {
        let ctx = match ctx() {
            Ok(c) => c,
            // No service means no reader. An empty list says that plainly and
            // lets the settings page offer its own words, rather than putting
            // a Windows error in front of a shopkeeper.
            Err(_) => return Ok(Vec::new()),
        };
        let mut buf = vec![0; 2048];
        let names = match ctx.list_readers(&mut buf) {
            Ok(n) => n,
            Err(pcsc::Error::NoReadersAvailable) => return Ok(Vec::new()),
            Err(e) => return Err(ApiError::new("NFC_UNAVAILABLE", format!("فهرست کارت‌خوان‌ها خوانده نشد: {e}"))),
        };
        Ok(names.map(|n| n.to_string_lossy().into_owned()).collect())
    }

    /// The uid of the card on the reader, or `None` when there is no card.
    ///
    /// No card is the common case by far -- this is called on a timer while
    /// the counter waits for a customer -- so it is an ordinary answer, not an
    /// error. A real fault still is one.
    pub fn read(reader: Option<&str>) -> ApiResult<Option<String>> {
        let ctx = ctx()?;
        let mut buf = vec![0; 2048];
        let names: Vec<_> = match ctx.list_readers(&mut buf) {
            Ok(n) => n.collect(),
            Err(pcsc::Error::NoReadersAvailable) => return Ok(None),
            Err(e) => return Err(ApiError::new("NFC_UNAVAILABLE", format!("فهرست کارت‌خوان‌ها خوانده نشد: {e}"))),
        };
        if names.is_empty() {
            return Ok(None);
        }
        // The chosen reader, or the only one. A name that is no longer
        // attached -- the shop moved the reader to another socket, or swapped
        // it -- falls back rather than failing, because the setting is a
        // preference, not a promise.
        let chosen = reader
            .and_then(|want| names.iter().find(|n| n.to_string_lossy() == want))
            .or_else(|| names.first())
            .expect("not empty");

        let card = match ctx.connect(chosen, ShareMode::Shared, Protocols::ANY) {
            Ok(c) => c,
            // Nothing on the antenna. The ordinary state between customers.
            Err(pcsc::Error::NoSmartcard) | Err(pcsc::Error::RemovedCard) => return Ok(None),
            Err(e) => return Err(ApiError::new("NFC_UNAVAILABLE", format!("ارتباط با کارت‌خوان قطع است: {e}"))),
        };

        let mut out = [0; 264];
        let resp = match card.transmit(&GET_UID, &mut out) {
            Ok(r) => r,
            Err(pcsc::Error::NoSmartcard) | Err(pcsc::Error::RemovedCard) => return Ok(None),
            Err(e) => return Err(ApiError::new("NFC_READ_FAILED", format!("کارت خوانده نشد: {e}"))),
        };
        // The last two bytes are the status word. 0x9000 is success; anything
        // else means the reader understood the question and declined, which
        // happens with cards that have no readable serial.
        if resp.len() < 2 || resp[resp.len() - 2..] != [0x90, 0x00] {
            return Err(ApiError::new("NFC_READ_FAILED", "این کارت شماره سریال قابل خواندن ندارد"));
        }
        let uid = &resp[..resp.len() - 2];
        if uid.is_empty() {
            return Err(ApiError::new("NFC_READ_FAILED", "این کارت شماره سریال قابل خواندن ندارد"));
        }
        Ok(Some(uid.iter().map(|b| format!("{b:02X}")).collect()))
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn readers() -> ApiResult<Vec<String>> {
        Ok(Vec::new())
    }

    pub fn read(_reader: Option<&str>) -> ApiResult<Option<String>> {
        Err(ApiError::new("NFC_UNAVAILABLE", "کارت‌خوان فقط در ویندوز پشتیبانی می‌شود"))
    }
}

pub use imp::{read, readers};
