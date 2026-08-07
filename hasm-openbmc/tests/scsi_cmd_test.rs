mod common;

use common::block_on;
use hasm_openbmc::{
    block::BlockDevice,
    drivers::usb_msc::{
        device::{EndpointError, ScsiDataSink, SendToHostError},
        scsi::{
            handle_scsi_cmd, PeripheralType, ScsiResponseFormat, ScsiStatus, ScsiVersion,
            CBW_SIGNATURE, DISK_SIZE, MSC_PRODUCT_NAME, MSC_PRODUCT_REVISION, MSC_VENDOR_NAME,
            SCSI_INQUIRY, SCSI_MODE_SENSE_6, SCSI_READ_10, SCSI_READ_CAPACITY_10,
            SCSI_READ_FORMAT_CAPACITIES, SCSI_REQUEST_SENSE, SCSI_TEST_UNIT_READY, SCSI_WRITE_10,
            SECTOR_COUNT, SECTOR_SIZE,
        },
        transport::Cbw,
    },
};
use std::vec::Vec;

#[derive(Default)]
struct MockSink {
    writes: Vec<Vec<u8>>,
    fail_residue: Option<u32>,
    fail_on_write: Option<usize>,
    write_attempts: usize,
}

impl ScsiDataSink for MockSink {
    async fn read(&mut self, _buf: &mut [u8]) -> Result<(), EndpointError> {
        Ok(())
    }

    async fn write(&mut self, buf: &[u8]) -> Result<(), SendToHostError> {
        self.write_attempts += 1;
        if let Some(residue) = self.fail_residue {
            return Err(SendToHostError {
                residue,
                usb_error: EndpointError::Disabled,
            });
        }
        if self.fail_on_write == Some(self.write_attempts) {
            return Err(SendToHostError {
                residue: buf.len() as u32,
                usb_error: EndpointError::Disabled,
            });
        }
        self.writes.push(buf.to_vec());
        Ok(())
    }
}

#[derive(Default)]
struct MockBlockDevice {
    read_block_lbas: Vec<u32>,
    fail_at_lba: Option<u32>,
}

impl BlockDevice for MockBlockDevice {
    async fn read_block(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), ()> {
        self.read_block_lbas.push(lba);
        if self.fail_at_lba == Some(lba) {
            return Err(());
        }
        buf.fill(lba as u8);
        Ok(())
    }

    async fn read_blocks(&mut self, _lba: u32, _buf: &mut [u8]) -> Result<(), ()> {
        unreachable!("READ(10) should stream through read_block");
    }
}

fn cbw_for(opcode: u8) -> Cbw {
    let mut cmd = [0u8; 16];
    cmd[0] = opcode;
    Cbw {
        signature: CBW_SIGNATURE,
        tag: 0x1234_5678,
        dtl: 0,
        flags: 0x80,
        cb_len: 10,
        cmd,
    }
}

fn read_10_cbw(lba: u32, blocks: u16, dtl: u32) -> Cbw {
    let mut cbw = cbw_for(SCSI_READ_10);
    cbw.dtl = dtl;
    cbw.cmd[2..6].copy_from_slice(&lba.to_be_bytes());
    cbw.cmd[7..9].copy_from_slice(&blocks.to_be_bytes());
    cbw
}

#[test]
fn test_unit_ready_returns_success_without_data_phase() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_TEST_UNIT_READY),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    assert_eq!(response.residue, 0);
    assert!(sink.writes.is_empty());
}

#[test]
fn request_sense_writes_fixed_no_sense_response() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_REQUEST_SENSE),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    assert_eq!(sink.writes.len(), 1);
    assert_eq!(sink.writes[0].len(), 18);
    assert_eq!(sink.writes[0][0], 0x70);
    assert_eq!(sink.writes[0][2], 0x00);
    assert_eq!(sink.writes[0][7], 10);
}

#[test]
fn request_sense_reports_sink_failure_residue() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink {
        fail_residue: Some(18),
        ..Default::default()
    };

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_REQUEST_SENSE),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, 18);
    assert!(sink.writes.is_empty());
}

#[test]
fn inquiry_writes_vendor_product_and_revision() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_INQUIRY),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    let payload = &sink.writes[0];
    assert_eq!(payload.len(), 36);
    assert_eq!(payload[0], PeripheralType::DirectAccess as u8);
    assert_eq!(payload[1], 0x80);
    assert_eq!(payload[2], ScsiVersion::SCSI2 as u8);
    assert_eq!(payload[3], ScsiResponseFormat::SPC2 as u8);
    assert_eq!(payload[4], 31);
    assert_eq!(&payload[8..16], MSC_VENDOR_NAME);
    assert_eq!(&payload[16..32], MSC_PRODUCT_NAME);
    assert_eq!(&payload[32..36], MSC_PRODUCT_REVISION);
}

#[test]
fn mode_sense_6_advertises_write_protected_media() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_MODE_SENSE_6),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    assert_eq!(
        sink.writes[0],
        [0x03, PeripheralType::DirectAccess as u8, 0x80, 0x00]
    );
}

#[test]
fn read_format_capacities_writes_single_formatted_descriptor() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_READ_FORMAT_CAPACITIES),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    let payload = &sink.writes[0];
    assert_eq!(payload.len(), 12);
    assert_eq!(payload[3], 0x08);
    assert_eq!(&payload[4..8], &SECTOR_COUNT.to_be_bytes());
    assert_eq!(payload[8], 0x02);
    assert_eq!(&payload[9..12], &SECTOR_SIZE.to_be_bytes()[1..4]);
}

#[test]
fn read_capacity_10_writes_last_lba_and_block_size() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_READ_CAPACITY_10),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    let payload = &sink.writes[0];
    assert_eq!(&payload[0..4], &(SECTOR_COUNT - 1).to_be_bytes());
    assert_eq!(&payload[4..8], &SECTOR_SIZE.to_be_bytes());
}

#[test]
fn capacity_related_commands_report_sink_failure() {
    let commands = [
        (SCSI_MODE_SENSE_6, 4),
        (SCSI_READ_FORMAT_CAPACITIES, 12),
        (SCSI_READ_CAPACITY_10, 8),
    ];

    for (opcode, residue) in commands {
        let mut block_device = MockBlockDevice::default();
        let mut sink = MockSink {
            fail_residue: Some(residue),
            ..Default::default()
        };

        let response = block_on(handle_scsi_cmd(
            &mut block_device,
            &mut sink,
            cbw_for(opcode),
        ));

        assert_eq!(response.status, ScsiStatus::ScsiFail);
        assert_eq!(response.residue, residue);
        assert!(sink.writes.is_empty());
    }
}

#[test]
fn read_10_streams_each_requested_block_to_sink() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();
    let cbw = read_10_cbw(4, 2, 1024);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    assert_eq!(block_device.read_block_lbas, [4, 5]);
    assert_eq!(sink.writes.len(), 2);
    assert!(sink.writes[0].iter().all(|byte| *byte == 4));
    assert!(sink.writes[1].iter().all(|byte| *byte == 5));
}

#[test]
fn read_10_honors_shorter_data_transfer_length() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();
    let cbw = read_10_cbw(9, 2, 700);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiSuccess);
    assert_eq!(sink.writes.len(), 2);
    assert_eq!(sink.writes[0].len(), 512);
    assert_eq!(sink.writes[1].len(), 188);
}

#[test]
fn read_10_fails_when_request_exceeds_disk_size() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();
    let cbw = read_10_cbw(SECTOR_COUNT, 1, SECTOR_SIZE);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, SECTOR_SIZE);
    assert!(block_device.read_block_lbas.is_empty());
    assert!(sink.writes.is_empty());
}

#[test]
fn read_10_fails_when_u32_offset_would_exceed_disk_size() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();
    let cbw = read_10_cbw(DISK_SIZE / SECTOR_SIZE - 1, 2, SECTOR_SIZE * 2);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, SECTOR_SIZE * 2);
    assert!(block_device.read_block_lbas.is_empty());
}

#[test]
fn read_10_fails_when_backend_read_fails() {
    let mut block_device = MockBlockDevice {
        fail_at_lba: Some(11),
        ..Default::default()
    };
    let mut sink = MockSink::default();
    let cbw = read_10_cbw(10, 2, 1024);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, 1024);
    assert_eq!(block_device.read_block_lbas, [10, 11]);
    assert_eq!(sink.writes.len(), 1);
}

#[test]
fn read_10_fails_with_remaining_residue_when_sink_write_fails_mid_transfer() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink {
        fail_on_write: Some(2),
        ..Default::default()
    };
    let cbw = read_10_cbw(20, 3, SECTOR_SIZE * 3);

    let response = block_on(handle_scsi_cmd(&mut block_device, &mut sink, cbw));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, SECTOR_SIZE * 2);
    assert_eq!(block_device.read_block_lbas, [20, 21]);
    assert_eq!(sink.writes.len(), 1);
    assert!(sink.writes[0].iter().all(|byte| *byte == 20));
}

#[test]
fn write_failure_returns_sink_residue() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink {
        fail_residue: Some(12),
        ..Default::default()
    };

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_INQUIRY),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, 12);
}

#[test]
fn dispatcher_fails_unknown_command_without_data_phase() {
    let mut block_device = MockBlockDevice::default();
    let mut sink = MockSink::default();

    let response = block_on(handle_scsi_cmd(
        &mut block_device,
        &mut sink,
        cbw_for(SCSI_WRITE_10),
    ));

    assert_eq!(response.status, ScsiStatus::ScsiFail);
    assert_eq!(response.residue, 0);
    assert!(sink.writes.is_empty());
}
