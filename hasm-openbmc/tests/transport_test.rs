use hasm_openbmc::drivers::usb_msc::{
    scsi::{CBW_SIGNATURE, CSW_SIGNATURE},
    transport::{Cbw, Csw},
};

#[test]
fn cbw_from_bytes_decodes_little_endian_fields() {
    let mut raw = [0u8; 31];
    raw[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
    raw[4..8].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    raw[8..12].copy_from_slice(&0x5566_7788u32.to_le_bytes());
    raw[12] = 0x80;
    raw[14] = 6;
    raw[15..21].copy_from_slice(&[0x12, 0, 0, 36, 0, 0]);

    let cbw = Cbw::from_bytes(&raw);

    assert_eq!(cbw.signature, CBW_SIGNATURE);
    assert_eq!(cbw.tag, 0x1122_3344);
    assert_eq!(cbw.dtl, 0x5566_7788);
    assert_eq!(cbw.flags, 0x80);
    assert_eq!(cbw.cb_len, 6);
    assert_eq!(&cbw.cmd[..6], &[0x12, 0, 0, 36, 0, 0]);
    assert_eq!(&cbw.cmd[6..], &[0; 10]);
}

#[test]
fn cbw_from_bytes_clamps_command_length_to_storage_size() {
    let mut raw = [0u8; 31];
    raw[0..4].copy_from_slice(&CBW_SIGNATURE.to_le_bytes());
    raw[14] = 31;
    for (idx, byte) in raw[15..31].iter_mut().enumerate() {
        *byte = idx as u8;
    }

    let cbw = Cbw::from_bytes(&raw);

    assert_eq!(cbw.cb_len, 16);
    assert_eq!(
        cbw.cmd,
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
    );
}

#[test]
fn csw_to_bytes_serializes_wire_format() {
    let csw = Csw::new(0xAABB_CCDD, 0x0102_0304, 1);
    let raw = csw.to_bytes();

    assert_eq!(&raw[0..4], &CSW_SIGNATURE.to_le_bytes());
    assert_eq!(&raw[4..8], &0xAABB_CCDDu32.to_le_bytes());
    assert_eq!(&raw[8..12], &0x0102_0304u32.to_le_bytes());
    assert_eq!(raw[12], 1);
}

#[test]
fn cbw_from_bytes_preserves_invalid_signature_for_command_loop_to_reject() {
    let mut raw = [0u8; 31];
    raw[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    raw[4..8].copy_from_slice(&0x0102_0304u32.to_le_bytes());
    raw[14] = 1;
    raw[15] = 0x12;

    let cbw = Cbw::from_bytes(&raw);

    assert_eq!(cbw.signature, 0xDEAD_BEEF);
    assert_eq!(cbw.tag, 0x0102_0304);
    assert_eq!(cbw.cb_len, 1);
    assert_eq!(cbw.cmd[0], 0x12);
}
