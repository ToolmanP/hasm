//! USB Mass Storage Class support.
//!
//! `device` owns descriptors and endpoints, `transport` handles CBW/CSW packet
//! layout, and `scsi` implements the small read-only command set used for boot.

#[cfg(not(feature = "host-test"))]
pub mod device;
#[cfg(feature = "host-test")]
pub mod device {
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum EndpointError {
        Disabled,
    }

    pub struct SendToHostError {
        pub residue: u32,
        pub usb_error: EndpointError,
    }

    #[allow(async_fn_in_trait)]
    pub trait ScsiDataSink {
        async fn read(&mut self, buf: &mut [u8]) -> Result<(), EndpointError>;
        async fn write(&mut self, buf: &[u8]) -> Result<(), SendToHostError>;
    }
}
pub mod transport;
pub mod scsi;
