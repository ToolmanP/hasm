mod common;

use common::block_on;
use hasm_openbmc::block::{cached_data::CachedData, BlockDevice};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct State {
    read_block_calls: usize,
    read_blocks_calls: usize,
    last_read_blocks_lba: Option<u32>,
}

#[derive(Default)]
struct MockBlockDevice {
    state: Rc<RefCell<State>>,
}

impl MockBlockDevice {
    fn with_state(state: Rc<RefCell<State>>) -> Self {
        Self { state }
    }
}

impl BlockDevice for MockBlockDevice {
    async fn read_block(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), ()> {
        self.state.borrow_mut().read_block_calls += 1;
        buf.fill(lba as u8);
        Ok(())
    }

    async fn read_blocks(&mut self, lba: u32, buf: &mut [u8]) -> Result<(), ()> {
        let mut state = self.state.borrow_mut();
        state.read_blocks_calls += 1;
        state.last_read_blocks_lba = Some(lba);

        for (idx, chunk) in buf.chunks_mut(512).enumerate() {
            chunk.fill((lba + idx as u32) as u8);
        }
        Ok(())
    }
}

#[test]
fn first_read_block_loads_cache_window_from_requested_lba() {
    let state = Rc::new(RefCell::new(State::default()));
    let inner = MockBlockDevice::with_state(Rc::clone(&state));
    let mut cache = CachedData::new(inner);
    let mut buf = [0u8; 512];

    block_on(cache.read_block(7, &mut buf)).unwrap();

    let state = state.borrow();
    assert_eq!(state.read_block_calls, 0);
    assert_eq!(state.read_blocks_calls, 1);
    assert_eq!(state.last_read_blocks_lba, Some(7));
    assert!(buf.iter().all(|byte| *byte == 7));
}

#[test]
fn second_read_inside_cache_window_does_not_call_backend_again() {
    let state = Rc::new(RefCell::new(State::default()));
    let inner = MockBlockDevice::with_state(Rc::clone(&state));
    let mut cache = CachedData::new(inner);
    let mut first = [0u8; 512];
    let mut second = [0u8; 512];

    block_on(cache.read_block(10, &mut first)).unwrap();
    block_on(cache.read_block(12, &mut second)).unwrap();

    let state = state.borrow();
    assert_eq!(state.read_block_calls, 0);
    assert_eq!(state.read_blocks_calls, 1);
    assert!(second.iter().all(|byte| *byte == 12));
}

#[test]
fn read_outside_cache_window_reloads_from_new_lba() {
    let state = Rc::new(RefCell::new(State::default()));
    let inner = MockBlockDevice::with_state(Rc::clone(&state));
    let mut cache = CachedData::new(inner);
    let mut buf = [0u8; 512];

    block_on(cache.read_block(1, &mut buf)).unwrap();
    block_on(cache.read_block(25, &mut buf)).unwrap();

    let state = state.borrow();
    assert_eq!(state.read_block_calls, 0);
    assert_eq!(state.read_blocks_calls, 2);
    assert_eq!(state.last_read_blocks_lba, Some(25));
    assert!(buf.iter().all(|byte| *byte == 25));
}

#[test]
fn read_blocks_bypasses_cache_and_delegates_to_inner_backend() {
    let state = Rc::new(RefCell::new(State::default()));
    let inner = MockBlockDevice::with_state(Rc::clone(&state));
    let mut cache = CachedData::new(inner);
    let mut buf = [0u8; 1024];

    block_on(cache.read_blocks(3, &mut buf)).unwrap();

    let state = state.borrow();
    assert_eq!(state.read_block_calls, 0);
    assert_eq!(state.read_blocks_calls, 1);
    assert_eq!(state.last_read_blocks_lba, Some(3));
    assert!(buf[..512].iter().all(|byte| *byte == 3));
    assert!(buf[512..].iter().all(|byte| *byte == 4));
}
