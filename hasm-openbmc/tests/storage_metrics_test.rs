use hasm_openbmc::storage_metrics::{MeasurementState, StorageMetrics, StorageSnapshot};

#[test]
fn fifth_scsi_read_starts_and_thirty_seconds_freezes_measurement() {
    let mut metrics = StorageMetrics::new();

    for now_us in [100_000, 200_000, 300_000, 400_000] {
        let token = metrics.begin_scsi_read(now_us);
        metrics.finish_scsi_read(token, now_us + 1_000, 512, false);
    }

    let warmup = metrics.snapshot(500_000);
    assert_eq!(warmup.state, MeasurementState::WarmingUp);
    assert_eq!(warmup.warmup_reads, 4);
    assert_eq!(warmup.scsi_read_commands, 0);

    let fifth = metrics.begin_scsi_read(1_000_000);
    metrics.finish_scsi_read(fifth, 1_005_000, 512, false);

    let measuring = metrics.snapshot(30_999_999);
    assert_eq!(measuring.state, MeasurementState::Measuring);
    assert_eq!(measuring.elapsed_us, 29_999_999);
    assert_eq!(measuring.scsi_read_commands, 1);
    assert_eq!(measuring.usb_bytes, 512);
    assert_eq!(measuring.scsi_total_us, 5_000);

    let complete = metrics.snapshot(31_000_000);
    assert_eq!(complete.state, MeasurementState::Complete);
    assert_eq!(complete.elapsed_us, 30_000_000);

    let late = metrics.begin_scsi_read(32_000_000);
    metrics.finish_scsi_read(late, 32_010_000, 4096, false);
    let frozen = metrics.snapshot(40_000_000);
    assert_eq!(frozen.scsi_read_commands, 1);
    assert_eq!(frozen.usb_bytes, 512);
    assert_eq!(frozen.elapsed_us, 30_000_000);
}

#[test]
fn active_window_accumulates_storage_path_events() {
    let mut metrics = StorageMetrics::new();
    for now_us in [1, 2, 3, 4] {
        let token = metrics.begin_scsi_read(now_us);
        metrics.finish_scsi_read(token, now_us, 0, false);
    }

    let token = metrics.begin_scsi_read(1_000);
    metrics.record_cache_hit(1_100);
    metrics.record_cache_miss(1_200);
    metrics.record_http(5_200, 4_000, 12_288, false);
    metrics.record_http(5_300, 100, 0, true);
    metrics.finish_scsi_read(token, 6_000, 512, false);

    let snapshot = metrics.snapshot(6_000);
    assert_eq!(snapshot.scsi_read_commands, 1);
    assert_eq!(snapshot.usb_bytes, 512);
    assert_eq!(snapshot.scsi_total_us, 5_000);
    assert_eq!(snapshot.scsi_max_us, 5_000);
    assert_eq!(snapshot.http_requests, 2);
    assert_eq!(snapshot.http_bytes, 12_288);
    assert_eq!(snapshot.http_total_us, 4_100);
    assert_eq!(snapshot.http_max_us, 4_000);
    assert_eq!(snapshot.cache_hits, 1);
    assert_eq!(snapshot.cache_misses, 1);
    assert_eq!(snapshot.failures, 1);
}

#[test]
fn completed_snapshot_derives_printable_performance_values() {
    let snapshot = StorageSnapshot {
        state: MeasurementState::Complete,
        warmup_reads: 4,
        elapsed_us: 30_000_000,
        scsi_read_commands: 12,
        usb_bytes: 6_144,
        scsi_total_us: 48_000,
        scsi_max_us: 5_000,
        http_requests: 3,
        http_bytes: 36_864,
        http_total_us: 15_000,
        http_max_us: 6_000,
        cache_hits: 9,
        cache_misses: 3,
        failures: 0,
    };

    assert_eq!(snapshot.usb_bytes_per_second(), 204);
    assert_eq!(snapshot.http_bytes_per_second(), 1_228);
    assert_eq!(snapshot.average_scsi_us(), 4_000);
    assert_eq!(snapshot.average_http_us(), 5_000);
    assert_eq!(snapshot.cache_hit_percent_x100(), 7_500);
}
