//! Pure MiBeacon decoding. No radio, discovery, cache, clock or publication.

/// The 16-bit Bluetooth service UUID (not part of the service-data slice).
pub const SERVICE_UUID: u16 = 0xfe95;
/// Application bound on service data, excluding the UUID and AD envelope.
pub const MAX_SERVICE_DATA: usize = 31;
/// Bound includes unknown TLVs, which never create measurements.
pub const MAX_OBJECTS: usize = 4;

/// Only measurements present in this advertisement, in native integer units.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Measurements {
    pub temperature_tenths_c: Option<i16>,
    pub humidity_tenths_percent: Option<u16>,
    pub battery_percent: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// An 8-bit counter is metadata, never a deduplication/replay key by itself.
    pub counter: u8,
    pub measurements: Measurements,
}

/// Errors contain no address, raw advertisement or secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    WrongService,
    TooLong,
    Truncated,
    UnsupportedVersion,
    UnsupportedControl,
    UnsupportedProduct,
    IdentityMismatch,
    Encrypted,
    TooManyObjects,
    InvalidObjectLength,
    DuplicateMeasurement,
    InvalidMeasurement,
    NoMeasurements,
}

/// Decode LYWSDCGQ service data, atomically. Both addresses use display/network
/// order; the embedded MiBeacon address uses the reverse byte order.
pub fn decode(
    service_uuid: u16,
    advertiser: [u8; 6],
    expected: [u8; 6],
    data: &[u8],
) -> Result<Frame, DecodeError> {
    if service_uuid != SERVICE_UUID {
        return Err(DecodeError::WrongService);
    }
    if data.len() > MAX_SERVICE_DATA {
        return Err(DecodeError::TooLong);
    }
    let header = data.get(..5).ok_or(DecodeError::Truncated)?;
    let control = u16::from_le_bytes([header[0], header[1]]);
    if control >> 12 != 2 {
        return Err(DecodeError::UnsupportedVersion);
    }
    if control & 8 != 0 {
        return Err(DecodeError::Encrypted);
    }
    // V2, embedded MAC and objects required. Only the informational bound flag
    // may vary. Capability/mesh/authentication/solicitation formats stay closed.
    if control & !0x0100 != 0x2050 {
        return Err(DecodeError::UnsupportedControl);
    }
    if u16::from_le_bytes([header[2], header[3]]) != 0x01aa {
        return Err(DecodeError::UnsupportedProduct);
    }
    let embedded = data.get(5..11).ok_or(DecodeError::Truncated)?;
    if advertiser != expected || !embedded.iter().rev().eq(expected.iter()) {
        return Err(DecodeError::IdentityMismatch);
    }

    // No shared state is touched until the whole payload has been validated.
    let mut measurements = Measurements::default();
    let mut remaining = &data[11..];
    let mut objects = 0;
    while !remaining.is_empty() {
        if objects == MAX_OBJECTS {
            return Err(DecodeError::TooManyObjects);
        }
        let object_header = remaining.get(..3).ok_or(DecodeError::Truncated)?;
        let kind = u16::from_le_bytes([object_header[0], object_header[1]]);
        let length = usize::from(object_header[2]);
        if length == 0 {
            return Err(DecodeError::InvalidObjectLength);
        }
        let object = remaining.get(3..3 + length).ok_or(DecodeError::Truncated)?;
        measurements.read_object(kind, object)?;
        objects += 1;
        remaining = &remaining[3 + length..];
    }
    if measurements == Measurements::default() {
        return Err(DecodeError::NoMeasurements);
    }
    Ok(Frame {
        counter: header[4],
        measurements,
    })
}

impl Measurements {
    fn read_object(&mut self, kind: u16, data: &[u8]) -> Result<(), DecodeError> {
        match (kind, data) {
            (0x1004, [low, high]) => {
                insert(
                    &mut self.temperature_tenths_c,
                    i16::from_le_bytes([*low, *high]),
                )?;
            }
            (0x1006, [low, high]) => {
                let humidity = humidity([*low, *high])?;
                insert(&mut self.humidity_tenths_percent, humidity)?;
            }
            (0x100a, [percent]) => {
                if *percent > 100 {
                    return Err(DecodeError::InvalidMeasurement);
                }
                insert(&mut self.battery_percent, *percent)?;
            }
            (0x100d, [t_low, t_high, h_low, h_high]) => {
                let humidity = humidity([*h_low, *h_high])?;
                insert(
                    &mut self.temperature_tenths_c,
                    i16::from_le_bytes([*t_low, *t_high]),
                )?;
                insert(&mut self.humidity_tenths_percent, humidity)?;
            }
            (0x1004 | 0x1006 | 0x100a | 0x100d, _) => {
                return Err(DecodeError::InvalidObjectLength);
            }
            // Unknown TLVs have already passed bounds validation. They never
            // create a point and cannot refresh a cached measurement.
            _ => {}
        }
        Ok(())
    }
}

fn humidity(bytes: [u8; 2]) -> Result<u16, DecodeError> {
    let value = u16::from_le_bytes(bytes);
    if value > 1000 {
        return Err(DecodeError::InvalidMeasurement);
    }
    Ok(value)
}

fn insert<T>(slot: &mut Option<T>, value: T) -> Result<(), DecodeError> {
    if slot.is_some() {
        return Err(DecodeError::DuplicateMeasurement);
    }
    *slot = Some(value);
    Ok(())
}

#[cfg(test)]
mod tests;
