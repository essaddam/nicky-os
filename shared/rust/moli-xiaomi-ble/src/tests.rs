use super::*;

// Entirely fictional identity. Values and byte sequences are hand-derived.
const ADDRESS: [u8; 6] = [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff];
const HEADER: [u8; 11] = [
    0x50, 0x20, 0xaa, 0x01, 7, 0xff, 0xee, 0xdd, 0xcc, 0xbb, 0xaa,
];
const CLIMATE: [u8; 7] = [0x0d, 0x10, 4, 0x85, 0xff, 0xc8, 0x01]; // -12.3 C, 45.6 %
const BATTERY: [u8; 4] = [0x0a, 0x10, 1, 73];

fn advertisement(objects: &[u8]) -> Vec<u8> {
    [HEADER.as_slice(), objects].concat()
}

fn read(data: &[u8]) -> Result<Frame, DecodeError> {
    decode(SERVICE_UUID, ADDRESS, ADDRESS, data)
}

#[test]
fn decodes_signed_temperature_humidity_and_battery_without_estimated_voltage() {
    let data = advertisement(&[CLIMATE.as_slice(), &BATTERY].concat());
    assert_eq!(
        read(&data),
        Ok(Frame {
            counter: 7,
            measurements: Measurements {
                temperature_tenths_c: Some(-123),
                humidity_tenths_percent: Some(456),
                battery_percent: Some(73),
            }
        })
    );
}

#[test]
fn decodes_individual_objects_and_percentage_boundaries() {
    for (objects, want) in [
        (
            vec![4, 0x10, 2, 0xeb, 0],
            Measurements {
                temperature_tenths_c: Some(235),
                ..Measurements::default()
            },
        ),
        (
            vec![6, 0x10, 2, 0, 0],
            Measurements {
                humidity_tenths_percent: Some(0),
                ..Measurements::default()
            },
        ),
        (
            vec![6, 0x10, 2, 0xe8, 3],
            Measurements {
                humidity_tenths_percent: Some(1000),
                ..Measurements::default()
            },
        ),
        (
            vec![0x0a, 0x10, 1, 0],
            Measurements {
                battery_percent: Some(0),
                ..Measurements::default()
            },
        ),
        (
            vec![0x0a, 0x10, 1, 100],
            Measurements {
                battery_percent: Some(100),
                ..Measurements::default()
            },
        ),
    ] {
        assert_eq!(read(&advertisement(&objects)).unwrap().measurements, want);
    }
}

#[test]
fn every_truncated_header_or_climate_object_is_rejected() {
    let data = advertisement(&CLIMATE);
    for end in 0..data.len() {
        assert!(read(&data[..end]).is_err(), "prefix {end}");
    }
    assert!(read(&data).is_ok());
}

#[test]
fn rejects_service_and_both_identity_mismatches() {
    let data = advertisement(&CLIMATE);
    assert_eq!(
        decode(0xffff, ADDRESS, ADDRESS, &data),
        Err(DecodeError::WrongService)
    );
    let mut other = ADDRESS;
    other[0] = 0;
    assert_eq!(
        decode(SERVICE_UUID, other, ADDRESS, &data),
        Err(DecodeError::IdentityMismatch)
    );
    assert_eq!(
        decode(SERVICE_UUID, ADDRESS, other, &data),
        Err(DecodeError::IdentityMismatch)
    );
    let mut bad = data;
    bad[5] ^= 1;
    assert_eq!(read(&bad), Err(DecodeError::IdentityMismatch));
}

#[test]
fn rejects_unknown_product_versions_encryption_and_control_variants() {
    let data = advertisement(&CLIMATE);
    let mut bad = data.clone();
    bad[2] = 0;
    assert_eq!(read(&bad), Err(DecodeError::UnsupportedProduct));
    for version in [0_u8, 1, 3, 4, 5, 15] {
        let mut bad = data.clone();
        bad[1] = version << 4;
        assert_eq!(read(&bad), Err(DecodeError::UnsupportedVersion));
    }
    let mut encrypted = data.clone();
    encrypted[0] |= 8;
    assert_eq!(read(&encrypted), Err(DecodeError::Encrypted));
    for bit in [0_u16, 1, 2, 4, 5, 6, 7, 9, 10, 11] {
        let mut bad = data.clone();
        let control = u16::from_le_bytes([bad[0], bad[1]]) ^ (1 << bit);
        bad[..2].copy_from_slice(&control.to_le_bytes());
        assert_eq!(
            read(&bad),
            Err(DecodeError::UnsupportedControl),
            "bit {bit}"
        );
    }
    let mut bound = data;
    bound[1] |= 1; // informational registered/bound flag
    assert!(read(&bound).is_ok());
}

#[test]
fn unknown_objects_are_skipped_only_when_fully_bounded() {
    let data = advertisement(&[&[0x34, 0x12, 2, 0xaa, 0xbb][..], &CLIMATE].concat());
    assert_eq!(
        read(&data).unwrap().measurements.temperature_tenths_c,
        Some(-123)
    );
    assert_eq!(
        read(&advertisement(&[0x34, 0x12, 1, 0])),
        Err(DecodeError::NoMeasurements)
    );
    assert_eq!(
        read(&advertisement(&[0x34, 0x12, 0])),
        Err(DecodeError::InvalidObjectLength)
    );
}

#[test]
fn malformed_tail_invalidates_even_a_valid_measurement() {
    for (tail, error) in [
        (vec![1], DecodeError::Truncated),
        (vec![1, 2], DecodeError::Truncated),
        (vec![1, 2, 3, 4], DecodeError::Truncated),
        (vec![0x0a, 0x10, 2, 50, 0], DecodeError::InvalidObjectLength),
        (vec![4, 0x10, 1, 0], DecodeError::InvalidObjectLength),
    ] {
        assert_eq!(
            read(&advertisement(&[CLIMATE.as_slice(), &tail].concat())),
            Err(error)
        );
    }
}

#[test]
fn duplicate_measurements_are_atomic_errors_even_if_equal() {
    for tail in [
        CLIMATE.to_vec(),
        vec![4, 0x10, 2, 0x85, 0xff],
        vec![6, 0x10, 2, 1, 0],
    ] {
        assert_eq!(
            read(&advertisement(&[CLIMATE.as_slice(), &tail].concat())),
            Err(DecodeError::DuplicateMeasurement)
        );
    }
    assert_eq!(
        read(&advertisement(&[BATTERY, BATTERY].concat())),
        Err(DecodeError::DuplicateMeasurement)
    );
}

#[test]
fn rejects_out_of_range_percentages_without_clamping_or_partial_result() {
    for object in [
        vec![6, 0x10, 2, 0xe9, 3],
        vec![0x0a, 0x10, 1, 101],
        vec![0x0d, 0x10, 4, 0, 0, 0xff, 0xff],
    ] {
        assert_eq!(
            read(&advertisement(&object)),
            Err(DecodeError::InvalidMeasurement)
        );
    }
}

#[test]
fn bounds_bytes_and_object_count_including_unknown_objects() {
    assert_eq!(read(&[0; MAX_SERVICE_DATA + 1]), Err(DecodeError::TooLong));
    let unknown = [0x34, 0x12, 1, 0];
    let mut objects = BATTERY.to_vec();
    for _ in 1..MAX_OBJECTS {
        objects.extend_from_slice(&unknown);
    }
    assert!(read(&advertisement(&objects)).is_ok());
    objects.extend_from_slice(&unknown);
    assert_eq!(
        read(&advertisement(&objects)),
        Err(DecodeError::TooManyObjects)
    );
    let exact = advertisement(&[&[0x34, 0x12, 13][..], &[0; 13], &BATTERY].concat());
    assert_eq!(exact.len(), MAX_SERVICE_DATA);
    assert_eq!(read(&exact).unwrap().measurements.battery_percent, Some(73));
}

#[test]
fn repeated_wrapped_or_restarted_counters_never_hide_changed_content() {
    for counter in [254, 255, 0, 0, 1, 255, 0] {
        let mut data = advertisement(&CLIMATE);
        data[4] = counter;
        assert_eq!(read(&data).unwrap().counter, counter);
        let mut changed = data.clone();
        changed[14] = 0x86; // -12.2 C, same counter
        assert_eq!(
            read(&changed).unwrap().measurements.temperature_tenths_c,
            Some(-122)
        );
        assert_eq!(
            read(&data).unwrap().measurements.temperature_tenths_c,
            Some(-123)
        );
    }
}

#[test]
fn battery_only_receptions_never_recreate_old_climate_measurements() {
    assert!(
        read(&advertisement(&CLIMATE))
            .unwrap()
            .measurements
            .temperature_tenths_c
            .is_some()
    );
    for _ in 0..100 {
        let frame = read(&advertisement(&BATTERY)).unwrap();
        assert_eq!(
            frame.measurements,
            Measurements {
                battery_percent: Some(73),
                ..Measurements::default()
            }
        );
    }
}
