//! Wakes a Switch 2 Pro Controller plugged into a Mac over USB.
//!
//! It sends no input until it has had a handshake on its vendor interface.
//! SDL can do that, but wants the input interface as well, which macOS holds
//! and gives up only to root. The vendor interface is free to anyone, so this
//! sends the handshake there and leaves reading the input to macOS.
//!
//! The commands are from SDL's SDL_hidapi_switch2.c (zlib licence); the button
//! order is as measured by procon2-mac (MIT).

use std::collections::HashSet;
use std::time::Duration;

use nusb::MaybeFuture;
use nusb::descriptors::TransferType;
use nusb::transfer::{Buffer, Bulk, Direction, In, Out};

const NINTENDO: u16 = 0x057e;
const PRO_2: u16 = 0x2069;

/// By position, as SDL names them: Nintendo's B is the bottom button, SDL's "a".
/// SDL's id for a controller holds its version (2.01 here) or zero.
pub fn mappings() -> String {
    ["01020000", "00000000"]
        .map(|version| {
            format!(
                "030000007e05000069200000{version},Nintendo Switch 2 Pro Controller,\
                 a:b0,b:b1,x:b2,y:b3,back:b14,start:b6,guide:b16,misc1:b17,misc2:b20,\
                 leftshoulder:b12,rightshoulder:b4,lefttrigger:b13,righttrigger:b5,\
                 leftstick:b15,rightstick:b7,dpup:b11,dpdown:b8,dpleft:b10,dpright:b9,\
                 paddle1:b18,paddle2:b19,leftx:a0,lefty:a1~,rightx:a2,righty:a3~,platform:Mac OS X,"
            )
        })
        .join("\n")
}

const HANDSHAKE: [&[u8]; 6] = [
    &[0x07, 0x91, 0, 0x01, 0, 0, 0, 0],
    // Which features to report, then turn them on.
    &[0x0c, 0x91, 0, 0x02, 0, 4, 0, 0, 0x27, 0, 0, 0],
    &[0x0c, 0x91, 0, 0x04, 0, 4, 0, 0, 0x27, 0, 0, 0],
    // Report 9: the one whose buttons and sticks the controller describes to the OS.
    &[0x03, 0x91, 0, 0x0a, 0, 4, 0, 0, 0x09, 0, 0, 0],
    // Start sending.
    &[0x03, 0x91, 0, 0x0d, 0, 8, 0, 0, 0x01, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    // First player light.
    &[0x09, 0x91, 0, 0x07, 0, 8, 0, 0, 0x01, 0, 0, 0, 0, 0, 0, 0],
];

fn wake(info: &nusb::DeviceInfo) -> Result<(), String> {
    let device = info.open().wait().map_err(|e| format!("open: {e}"))?;
    let config = device.active_configuration().map_err(|e| format!("configuration: {e}"))?;
    let vendor = config.interface_alt_settings().find(|i| i.class() == 0xff).ok_or("no vendor interface")?;
    let bulk = |d| vendor.endpoints().find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == d).map(|e| e.address());
    let (to, from) = (bulk(Direction::Out).ok_or("no way in")?, bulk(Direction::In).ok_or("no way out")?);
    let number = vendor.interface_number();
    let interface = device.claim_interface(number).wait().map_err(|e| format!("claim interface {number}: {e}"))?;
    let mut to = interface.endpoint::<Bulk, Out>(to).map_err(|e| e.to_string())?;
    let mut from = interface.endpoint::<Bulk, In>(from).map_err(|e| e.to_string())?;
    for command in HANDSHAKE {
        to.transfer_blocking(command.to_vec().into(), Duration::from_secs(1)).status.map_err(|e| format!("command {:#04x}: {e}", command[0]))?;
        // The answer only has to be taken, so the next one has room.
        let size = from.max_packet_size();
        let _ = from.transfer_blocking(Buffer::new(size), Duration::from_millis(100));
    }
    Ok(())
}

/// Wakes each one once, as it's plugged in.
pub fn watch() {
    let mut seen = HashSet::new();
    loop {
        if let Ok(devices) = nusb::list_devices().wait() {
            let found: Vec<_> = devices.filter(|d| (d.vendor_id(), d.product_id()) == (NINTENDO, PRO_2)).collect();
            seen.retain(|id| found.iter().any(|d| d.id() == *id));
            for d in found {
                if seen.insert(d.id()) {
                    println!("         Switch 2 Pro handshake: {}", wake(&d).map_or_else(|e| format!("FAILED, {e}"), |()| "sent".into()));
                }
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
