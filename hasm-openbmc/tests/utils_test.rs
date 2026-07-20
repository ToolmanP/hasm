use hasm_openbmc::utils::{dump_system_info, format_ip, itoa, u32_to_ascii, Ipv4Address};

#[test]
fn itoa_formats_zero_and_u16_boundaries() {
    let mut buf = [0u8; 5];

    assert_eq!(itoa(0, &mut buf), b"0");
    assert_eq!(itoa(7, &mut buf), b"7");
    assert_eq!(itoa(12345, &mut buf), b"12345");
    assert_eq!(itoa(u16::MAX, &mut buf), b"65535");
}

#[test]
fn u32_to_ascii_formats_zero_and_large_values() {
    let mut buf = [0u8; 10];

    assert_eq!(u32_to_ascii(0, &mut buf), b"0");
    assert_eq!(u32_to_ascii(1_000_000, &mut buf), b"1000000");
    assert_eq!(u32_to_ascii(u32::MAX, &mut buf), b"4294967295");
}

#[test]
fn format_ip_writes_dotted_decimal_octets() {
    let mut buf = [0u8; 15];

    assert_eq!(
        format_ip(Ipv4Address::new(0, 0, 0, 0), &mut buf),
        b"0.0.0.0"
    );
    assert_eq!(
        format_ip(Ipv4Address::new(169, 254, 1, 2), &mut buf),
        b"169.254.1.2"
    );
    assert_eq!(
        format_ip(Ipv4Address::new(255, 255, 255, 255), &mut buf),
        b"255.255.255.255"
    );
}

#[test]
fn dump_system_info_selects_matching_power_state() {
    let on = dump_system_info("1", true);
    let off = dump_system_info("1", false);

    assert!(on.contains(r#""PowerState": "On""#));
    assert!(off.contains(r#""PowerState": "Off""#));
    assert!(on.contains("/redfish/v1/Systems/1/Actions/ComputerSystem.Reset"));
    assert!(off.contains("/redfish/v1/Systems/1/Actions/ComputerSystem.Reset"));
}
