//! Storage-path performance counters used by the hardware performance firmware.

/// Number of SCSI READ(10) commands ignored before measurement begins.
pub const WARMUP_READS: u32 = 4;
/// Fixed measurement duration in microseconds.
pub const MEASUREMENT_DURATION_US: u64 = 30_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementState {
    WarmingUp,
    Measuring,
    Complete,
}

impl MeasurementState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WarmingUp => "warming_up",
            Self::Measuring => "measuring",
            Self::Complete => "complete",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ReadToken {
    active: bool,
    started_us: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct StorageSnapshot {
    pub state: MeasurementState,
    pub warmup_reads: u32,
    pub elapsed_us: u64,
    pub scsi_read_commands: u32,
    pub usb_bytes: u64,
    pub scsi_total_us: u64,
    pub scsi_max_us: u64,
    pub http_requests: u32,
    pub http_bytes: u64,
    pub http_total_us: u64,
    pub http_max_us: u64,
    pub cache_hits: u32,
    pub cache_misses: u32,
    pub failures: u32,
}

impl StorageSnapshot {
    fn rate_per_second(value: u64, elapsed_us: u64) -> u64 {
        value.saturating_mul(1_000_000) / elapsed_us.max(1)
    }

    pub fn usb_bytes_per_second(self) -> u64 {
        Self::rate_per_second(self.usb_bytes, self.elapsed_us)
    }

    pub fn http_bytes_per_second(self) -> u64 {
        Self::rate_per_second(self.http_bytes, self.elapsed_us)
    }

    pub fn average_scsi_us(self) -> u64 {
        self.scsi_total_us / u64::from(self.scsi_read_commands.max(1))
    }

    pub fn average_http_us(self) -> u64 {
        self.http_total_us / u64::from(self.http_requests.max(1))
    }

    /// Cache hit percentage multiplied by 100, so 75.00% is returned as 7500.
    pub fn cache_hit_percent_x100(self) -> u64 {
        let accesses = u64::from(self.cache_hits) + u64::from(self.cache_misses);
        u64::from(self.cache_hits).saturating_mul(10_000) / accesses.max(1)
    }
}

pub struct StorageMetrics {
    state: MeasurementState,
    received_reads: u32,
    started_us: u64,
    frozen_elapsed_us: u64,
    scsi_read_commands: u32,
    usb_bytes: u64,
    scsi_total_us: u64,
    scsi_max_us: u64,
    http_requests: u32,
    http_bytes: u64,
    http_total_us: u64,
    http_max_us: u64,
    cache_hits: u32,
    cache_misses: u32,
    failures: u32,
}

impl Default for StorageMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl StorageMetrics {
    pub const fn new() -> Self {
        Self {
            state: MeasurementState::WarmingUp,
            received_reads: 0,
            started_us: 0,
            frozen_elapsed_us: 0,
            scsi_read_commands: 0,
            usb_bytes: 0,
            scsi_total_us: 0,
            scsi_max_us: 0,
            http_requests: 0,
            http_bytes: 0,
            http_total_us: 0,
            http_max_us: 0,
            cache_hits: 0,
            cache_misses: 0,
            failures: 0,
        }
    }

    fn advance(&mut self, now_us: u64) {
        if self.state == MeasurementState::Measuring
            && now_us.saturating_sub(self.started_us) >= MEASUREMENT_DURATION_US
        {
            self.state = MeasurementState::Complete;
            self.frozen_elapsed_us = MEASUREMENT_DURATION_US;
        }
    }

    fn is_measuring(&mut self, now_us: u64) -> bool {
        self.advance(now_us);
        self.state == MeasurementState::Measuring
    }

    pub fn begin_scsi_read(&mut self, now_us: u64) -> ReadToken {
        self.advance(now_us);
        if self.state == MeasurementState::WarmingUp {
            self.received_reads = self.received_reads.saturating_add(1);
            if self.received_reads > WARMUP_READS {
                self.state = MeasurementState::Measuring;
                self.started_us = now_us;
            }
        }
        ReadToken {
            active: self.state == MeasurementState::Measuring,
            started_us: now_us,
        }
    }

    pub fn finish_scsi_read(&mut self, token: ReadToken, now_us: u64, bytes: u32, failed: bool) {
        if !token.active || !self.is_measuring(now_us) {
            return;
        }
        let duration_us = now_us.saturating_sub(token.started_us);
        self.scsi_read_commands = self.scsi_read_commands.saturating_add(1);
        self.usb_bytes = self.usb_bytes.saturating_add(bytes as u64);
        self.scsi_total_us = self.scsi_total_us.saturating_add(duration_us);
        self.scsi_max_us = self.scsi_max_us.max(duration_us);
        if failed {
            self.failures = self.failures.saturating_add(1);
        }
    }

    pub fn record_http(&mut self, now_us: u64, duration_us: u64, bytes: u32, failed: bool) {
        if !self.is_measuring(now_us) {
            return;
        }
        self.http_requests = self.http_requests.saturating_add(1);
        self.http_bytes = self.http_bytes.saturating_add(bytes as u64);
        self.http_total_us = self.http_total_us.saturating_add(duration_us);
        self.http_max_us = self.http_max_us.max(duration_us);
        if failed {
            self.failures = self.failures.saturating_add(1);
        }
    }

    pub fn record_cache_hit(&mut self, now_us: u64) {
        if self.is_measuring(now_us) {
            self.cache_hits = self.cache_hits.saturating_add(1);
        }
    }

    pub fn record_cache_miss(&mut self, now_us: u64) {
        if self.is_measuring(now_us) {
            self.cache_misses = self.cache_misses.saturating_add(1);
        }
    }

    pub fn snapshot(&mut self, now_us: u64) -> StorageSnapshot {
        self.advance(now_us);
        let elapsed_us = match self.state {
            MeasurementState::WarmingUp => 0,
            MeasurementState::Measuring => now_us.saturating_sub(self.started_us),
            MeasurementState::Complete => self.frozen_elapsed_us,
        };
        StorageSnapshot {
            state: self.state,
            warmup_reads: self.received_reads.min(WARMUP_READS),
            elapsed_us,
            scsi_read_commands: self.scsi_read_commands,
            usb_bytes: self.usb_bytes,
            scsi_total_us: self.scsi_total_us,
            scsi_max_us: self.scsi_max_us,
            http_requests: self.http_requests,
            http_bytes: self.http_bytes,
            http_total_us: self.http_total_us,
            http_max_us: self.http_max_us,
            cache_hits: self.cache_hits,
            cache_misses: self.cache_misses,
            failures: self.failures,
        }
    }
}

#[cfg(target_arch = "arm")]
mod global {
    use super::{ReadToken, StorageMetrics, StorageSnapshot};
    use core::cell::RefCell;
    use critical_section::Mutex;

    static METRICS: Mutex<RefCell<StorageMetrics>> =
        Mutex::new(RefCell::new(StorageMetrics::new()));

    fn with_metrics<R>(f: impl FnOnce(&mut StorageMetrics) -> R) -> R {
        critical_section::with(|cs| f(&mut METRICS.borrow(cs).borrow_mut()))
    }

    pub fn begin_scsi_read(now_us: u64) -> ReadToken {
        with_metrics(|metrics| metrics.begin_scsi_read(now_us))
    }

    pub fn finish_scsi_read(token: ReadToken, now_us: u64, bytes: u32, failed: bool) {
        with_metrics(|metrics| metrics.finish_scsi_read(token, now_us, bytes, failed));
    }

    pub fn record_http(now_us: u64, duration_us: u64, bytes: u32, failed: bool) {
        with_metrics(|metrics| metrics.record_http(now_us, duration_us, bytes, failed));
    }

    pub fn record_cache_hit(now_us: u64) {
        with_metrics(|metrics| metrics.record_cache_hit(now_us));
    }

    pub fn record_cache_miss(now_us: u64) {
        with_metrics(|metrics| metrics.record_cache_miss(now_us));
    }

    pub fn snapshot(now_us: u64) -> StorageSnapshot {
        with_metrics(|metrics| metrics.snapshot(now_us))
    }
}

#[cfg(target_arch = "arm")]
pub use global::*;
