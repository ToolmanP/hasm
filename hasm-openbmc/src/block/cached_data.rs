//! Small read-through cache for block backends.
//!
//! Raspberry Pi boot and OS probing tend to read nearby sectors repeatedly:
//! partition tables, FAT metadata, boot files, and filesystem headers are often
//! revisited in short bursts. Fetching those sectors one-by-one from the remote
//! HTTP image server would create many TCP connections and visible boot latency.
//!
//! This cache grabs 24 sectors at a time, stores them in a single static buffer,
//! and serves subsequent `read_block` calls directly while the requested LBA is
//! still inside that window.
//!
//! The cache is intentionally simple:
//! - one window, no eviction policy beyond replacement on miss;
//! - no write-back path, because the exported USB disk is read-only;
//! - static storage, because the firmware has no heap allocator.
//!
//! `read_blocks` bypasses the cache. Large contiguous transfers already give the
//! underlying backend enough context to optimize the request.

#[cfg(not(feature = "host-test"))]
use defmt::info;

use crate::block::BlockDevice;

#[cfg(not(feature = "host-test"))]
static CACHE_BUF: static_cell::StaticCell<[u8; 24 * 512]> = static_cell::StaticCell::new();

/// Read-through cache wrapper for any `BlockDevice`.
pub struct CachedData<D: BlockDevice> {
    /// Backend that actually owns the storage or network connection.
    inner: D,
    /// Cached sector data for the current window.
    #[cfg(not(feature = "host-test"))]
    data: &'static mut [u8; 24 * 512],
    #[cfg(feature = "host-test")]
    data: [u8; 24 * 512],
    /// First LBA represented by `data`.
    start_lba: u32,
    /// Whether `data` contains a loaded window.
    valid: bool,
    /// Enable storage-path metrics for the dedicated performance firmware.
    measure: bool,
}

impl<D: BlockDevice> CachedData<D> {
    /// Create a cache around `inner` and allocate its static sector window.
    pub fn new(inner: D) -> Self {
        Self {
            inner,
            #[cfg(not(feature = "host-test"))]
            data: CACHE_BUF.init([0u8; 24 * 512]),
            #[cfg(feature = "host-test")]
            data: [0u8; 24 * 512],
            start_lba: 0,
            valid: false,
            measure: false,
        }
    }

    /// Create a cache that records events for the dedicated performance firmware.
    pub fn new_measured(inner: D) -> Self {
        let mut cache = Self::new(inner);
        cache.measure = true;
        cache
    }
}

impl<D: BlockDevice> BlockDevice for CachedData<D> {
    /// Read one sector through the cache window.
    ///
    /// `lba` is the requested sector number and `buf` must be large enough for
    /// one 512-byte sector. A cache hit copies directly from the local window; a
    /// miss reloads 24 sectors from the inner backend starting at `lba`.
    async fn read_block(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), ()> {
        let max_cached_blocks = (self.data.len() / 512) as u32;
        // Fast path: the requested sector falls inside the current cache
        // window, so no backend I/O or TCP connection is needed.
        if self.valid && lba >= self.start_lba && lba < self.start_lba + max_cached_blocks {
            #[cfg(target_arch = "arm")]
            if self.measure {
                crate::storage_metrics::record_cache_hit(embassy_time::Instant::now().as_micros());
            }

            let offset = (lba - self.start_lba) as usize;
            buf.copy_from_slice(&self.data[offset * 512..(offset + 1) * 512]);
            return Ok(());
        }

        // triggers a new cache load
        // On a miss, align the new cache window exactly at the requested LBA.
        // This favors forward sequential reads, which are the common case while
        // firmware and bootloaders scan the virtual USB disk.
        #[cfg(not(feature = "host-test"))]
        info!(
            "Cache miss for LBA {}, loading blocks {}-{}",
            lba,
            lba,
            lba + max_cached_blocks - 1
        );
        #[cfg(target_arch = "arm")]
        if self.measure {
            crate::storage_metrics::record_cache_miss(embassy_time::Instant::now().as_micros());
        }
        self.start_lba = lba;
        self.inner.read_blocks(lba, &mut self.data[..]).await?;
        self.valid = true;
        let offset = (lba - self.start_lba) as usize;
        buf.copy_from_slice(&self.data[offset * 512..(offset + 1) * 512]);
        Ok(())
    }

    /// Read a contiguous range by delegating directly to the inner backend.
    ///
    /// This intentionally bypasses the single-sector cache because callers that
    /// already request a larger range give the backend enough information to do
    /// an efficient transfer, especially for remote HTTP Range reads.
    async fn read_blocks(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), ()> {
        self.inner.read_blocks(lba, buf).await?;
        Ok(())
    }
}
