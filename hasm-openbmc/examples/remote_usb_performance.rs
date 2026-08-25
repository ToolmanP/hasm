#![no_std]
#![no_main]

//! Dedicated firmware for measuring the remote HTTP-to-USB boot path.

use defmt::*;
use embassy_executor::Spawner;
use embassy_time::{Instant, Timer};
use hasm_openbmc::{
    block::{cached_data::CachedData, remote::RemoteBlockDevice},
    config::get_host_ip,
    consts::IMG_SERVER_PORT,
    drivers::{ethernet::ethernet_device, usb_msc::device::MSCDev},
    hal::init::sys_init,
    net::{init_eth_stack, net_task},
    services::virtual_usb::{remote_performance_usb_task, usb_device_task},
    storage_metrics::{self, MeasurementState, StorageSnapshot},
};
use {defmt_rtt as _, panic_probe as _};

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = sys_init();
    let eth_device = ethernet_device(
        p.ETH, p.PA1, p.PA2, p.PC1, p.PA7, p.PC4, p.PC5, p.PG13, p.PG14, p.PG11,
    );
    let (stack, runner) = init_eth_stack(eth_device);
    stack.wait_config_up().await;
    unwrap!(spawner.spawn(net_task(runner)));

    let mut msc_dev = MSCDev::init();
    msc_dev.new(p.USB_OTG_FS, p.PA12, p.PA11);
    let usb = match msc_dev.usb_device.take() {
        Some(usb) => usb,
        None => {
            error!("USB device build failed");
            return;
        }
    };
    unwrap!(spawner.spawn(usb_device_task(usb)));

    let backend = RemoteBlockDevice::new_measured(stack, get_host_ip(), IMG_SERVER_PORT);
    let cache = CachedData::new_measured(backend);
    unwrap!(spawner.spawn(remote_performance_usb_task(cache, msc_dev)));

    info!("remote USB performance firmware ready; waiting for SCSI READ(10)");
    report_and_exit().await;
}

async fn report_and_exit() -> ! {
    let snapshot = loop {
        let snapshot = storage_metrics::snapshot(Instant::now().as_micros());
        if snapshot.state == MeasurementState::Complete {
            break snapshot;
        }
        Timer::after_millis(100).await;
    };

    print_report(snapshot);
    info!("remote USB performance test finished; exiting");

    // Give probe-rs time to drain the final RTT frames before SYS_EXIT halts
    // the target and terminates this `cargo run` invocation.
    Timer::after_millis(500).await;
    let passed = snapshot.scsi_read_commands > 0
        && snapshot.usb_bytes > 0
        && snapshot.http_requests > 0
        && snapshot.failures == 0;
    let status = if passed {
        cortex_m_semihosting::debug::EXIT_SUCCESS
    } else {
        cortex_m_semihosting::debug::EXIT_FAILURE
    };
    cortex_m_semihosting::debug::exit(status);

    loop {
        cortex_m::asm::wfi();
    }
}

fn print_report(snapshot: StorageSnapshot) {
    let hit_rate = snapshot.cache_hit_percent_x100();
    cortex_m_semihosting::hprintln!("\n=== Remote USB boot performance result ===");
    cortex_m_semihosting::hprintln!(
        "measurement: elapsed_us={}, warmup_reads={}",
        snapshot.elapsed_us,
        snapshot.warmup_reads
    );
    cortex_m_semihosting::hprintln!(
        "SCSI READ(10): commands={}, USB bytes={}, avg={} us, max={} us, throughput={} bytes/s",
        snapshot.scsi_read_commands,
        snapshot.usb_bytes,
        snapshot.average_scsi_us(),
        snapshot.scsi_max_us,
        snapshot.usb_bytes_per_second()
    );
    cortex_m_semihosting::hprintln!(
        "HTTP Range: requests={}, bytes={}, avg={} us, max={} us, throughput={} bytes/s",
        snapshot.http_requests,
        snapshot.http_bytes,
        snapshot.average_http_us(),
        snapshot.http_max_us,
        snapshot.http_bytes_per_second()
    );
    cortex_m_semihosting::hprintln!(
        "cache: hits={}, misses={}, hit_rate={}.{:02}%, failures={}",
        snapshot.cache_hits,
        snapshot.cache_misses,
        hit_rate / 100,
        hit_rate % 100,
        snapshot.failures
    );
    cortex_m_semihosting::hprintln!("==========================================");
}
