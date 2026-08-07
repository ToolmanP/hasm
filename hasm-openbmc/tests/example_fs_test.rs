mod common;

use common::block_on;
use hasm_openbmc::block::{
    example_fs::{ExampleBlockDevice, BOOT_SECTOR, FAT_SECTOR, HELLO_DATA_SECTOR, ROOT_DIR_SECTOR},
    BlockDevice,
};

#[test]
fn boot_sector_contains_fat16_bpb_fields() {
    assert_eq!(&BOOT_SECTOR[0..3], &[0xEB, 0x3C, 0x90]);
    assert_eq!(&BOOT_SECTOR[3..11], b"MSDOS5.0");
    assert_eq!(u16::from_le_bytes([BOOT_SECTOR[11], BOOT_SECTOR[12]]), 512);
    assert_eq!(BOOT_SECTOR[13], 16);
    assert_eq!(u16::from_le_bytes([BOOT_SECTOR[14], BOOT_SECTOR[15]]), 1);
    assert_eq!(BOOT_SECTOR[16], 2);
    assert_eq!(u16::from_le_bytes([BOOT_SECTOR[17], BOOT_SECTOR[18]]), 512);
    assert_eq!(BOOT_SECTOR[21], 0xF8);
    assert_eq!(u16::from_le_bytes([BOOT_SECTOR[22], BOOT_SECTOR[23]]), 256);
    assert_eq!(
        u32::from_le_bytes([
            BOOT_SECTOR[32],
            BOOT_SECTOR[33],
            BOOT_SECTOR[34],
            BOOT_SECTOR[35],
        ]),
        524_288
    );
    assert_eq!(&BOOT_SECTOR[43..54], b"RUST DISK  ");
    assert_eq!(&BOOT_SECTOR[54..62], b"FAT16   ");
    assert_eq!(&BOOT_SECTOR[510..512], &[0x55, 0xAA]);
}

#[test]
fn fat_sector_marks_reserved_clusters_and_file_cluster() {
    assert_eq!(&FAT_SECTOR[0..2], &[0xF8, 0xFF]);
    assert_eq!(&FAT_SECTOR[2..4], &[0xFF, 0xFF]);
    assert_eq!(&FAT_SECTOR[4..6], &[0xFF, 0xFF]);
    assert!(FAT_SECTOR[6..].iter().all(|byte| *byte == 0));
}

#[test]
fn root_dir_exposes_hello_txt_entry() {
    assert_eq!(&ROOT_DIR_SECTOR[0..11], b"HELLO   TXT");
    assert_eq!(ROOT_DIR_SECTOR[11], 0x20);
    assert_eq!(
        u16::from_le_bytes([ROOT_DIR_SECTOR[0x1A], ROOT_DIR_SECTOR[0x1B]]),
        2
    );
    assert_eq!(
        u32::from_le_bytes([
            ROOT_DIR_SECTOR[0x1C],
            ROOT_DIR_SECTOR[0x1D],
            ROOT_DIR_SECTOR[0x1E],
            ROOT_DIR_SECTOR[0x1F],
        ]),
        29
    );
}

#[test]
fn hello_data_sector_contains_file_contents_and_zero_padding() {
    let text = b"Welcome to 256MB Rust Disk!\r\n";

    assert_eq!(&HELLO_DATA_SECTOR[..text.len()], text);
    assert!(HELLO_DATA_SECTOR[text.len()..].iter().all(|byte| *byte == 0));
}

#[test]
fn read_block_serves_sparse_fat16_layout_sectors() {
    let mut device = ExampleBlockDevice;
    let mut buf = [0u8; 512];

    block_on(device.read_block(0, &mut buf)).unwrap();
    assert_eq!(buf, BOOT_SECTOR);

    block_on(device.read_block(1, &mut buf)).unwrap();
    assert_eq!(buf, FAT_SECTOR);

    block_on(device.read_block(257, &mut buf)).unwrap();
    assert_eq!(buf, FAT_SECTOR);

    block_on(device.read_block(513, &mut buf)).unwrap();
    assert_eq!(buf, ROOT_DIR_SECTOR);

    block_on(device.read_block(545, &mut buf)).unwrap();
    assert_eq!(buf, HELLO_DATA_SECTOR);
}

#[test]
fn read_block_zero_fills_unused_sectors() {
    let mut device = ExampleBlockDevice;
    let mut buf = [0xAAu8; 512];

    block_on(device.read_block(99, &mut buf)).unwrap();

    assert!(buf.iter().all(|byte| *byte == 0));
}

#[test]
fn read_blocks_combines_multiple_sector_responses() {
    let mut device = ExampleBlockDevice;
    let mut buf = [0xAAu8; 1024];

    block_on(device.read_blocks(0, &mut buf)).unwrap();

    assert_eq!(&buf[..512], &BOOT_SECTOR);
    assert_eq!(&buf[512..], &FAT_SECTOR);
}

#[test]
fn default_write_block_keeps_example_device_read_only() {
    let mut device = ExampleBlockDevice;
    let buf = [0xAAu8; 512];

    assert_eq!(block_on(device.write_block(0, &buf)), Err(()));
}
