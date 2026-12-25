// SPDX-License-Identifier: Apache-2.0

//! Hands unused heap memory back to the system once the process's work is
//! done.
//!
//! glibc keeps what a program frees for its next allocation, and small blocks
//! that outlive a document keep whole pages between them. The rayon threads
//! that extract pages each have a heap of their own, so after a few large
//! documents the server held far more than it used. On a small board, where
//! every service and the GPU share one memory, that is what the next service
//! lacks.
//!
//! A thread looks at the processor time of the process once a second. The
//! first second that used almost none, after work since the last trim, is the
//! end of that work, and is followed by one `malloc_trim`. A server that stays
//! busy is left alone.
//!
//! The unused end of a heap that belongs to a thread stays: glibc returns it
//! only when that thread frees something, and only past a threshold.

use std::time::Duration;

/// How often the processor time is looked at.
const PERIOD: Duration = Duration::from_secs(1);

/// A period that used less than this was idle. The timers of the runtime and
/// of idle connections use well under it.
const IDLE: Duration = Duration::from_millis(10);

/// Work that is worth a trim after it. Little enough that a trim in the middle
/// of a document, while a slow client reads it, is followed by one after its
/// end. The timers of an idle process add up to it in some minutes too; that
/// trim finds nothing and costs a fraction of a millisecond.
const WORKED: Duration = Duration::from_millis(10);

/// Tells from the processor time used so far when a piece of work is over.
#[derive(Debug)]
struct Watch {
    /// The processor time at the last look.
    looked: Duration,
    /// The processor time after the last trim.
    trimmed: Duration,
}

impl Watch {
    /// Start with the processor time used up to now.
    const fn new(used: Duration) -> Self {
        Self {
            looked: used,
            trimmed: used,
        }
    }

    /// Whether the period that ends now, with `used` in all, was the first
    /// idle one after work.
    fn work_is_over(&mut self, used: Duration) -> bool {
        let idle = used.saturating_sub(self.looked) < IDLE;
        self.looked = used;
        idle && used.saturating_sub(self.trimmed) >= WORKED
    }

    /// Note a trim, which itself brought the processor time to `used`.
    const fn trimmed(&mut self, used: Duration) {
        self.looked = used;
        self.trimmed = used;
    }
}

/// Start the thread, which runs for as long as the process does.
///
/// # Errors
///
/// When the system has no thread to give, or no processor time to read.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn start() -> std::io::Result<()> {
    let mut watch = Watch::new(glibc::processor_time()?);
    std::thread::Builder::new()
        .name("idle-trim".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(PERIOD);
                let used = glibc::processor_time().expect("it could be read at the start");
                if watch.work_is_over(used) {
                    glibc::trim();
                    watch.trimmed(glibc::processor_time().expect("it could be read just now"));
                }
            }
        })?;
    Ok(())
}

/// Another system's allocator has its own way to give memory back.
///
/// # Errors
///
/// None.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn start() -> std::io::Result<()> {
    Ok(())
}

/// The two calls into the C library, the only unsafe code of this crate.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[expect(unsafe_code, reason = "no safe crate offers malloc_trim")]
mod glibc {
    use std::time::Duration;

    /// The processor time that all threads of the process have used.
    pub(super) fn processor_time() -> std::io::Result<Duration> {
        let mut used = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `used` is a valid timespec that nothing else refers to.
        if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &raw mut used) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let seconds = u64::try_from(used.tv_sec).map_err(std::io::Error::other)?;
        let nanos = u32::try_from(used.tv_nsec).map_err(std::io::Error::other)?;
        Ok(Duration::new(seconds, nanos))
    }

    /// Give the free pages of every heap back.
    pub(super) fn trim() {
        // SAFETY: may be called at any time from any thread, takes the locks
        // of the heaps itself, and touches free memory only.
        unsafe { libc::malloc_trim(0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The looks, by number, that are followed by a trim, when the process
    /// uses `periods` milliseconds of processor time between them and a trim
    /// takes `trim`.
    fn trims(periods: &[u64], trim: u64) -> Vec<usize> {
        let mut used = Duration::from_secs(5);
        let mut watch = Watch::new(used);
        let mut trims = Vec::new();
        for (look, period) in periods.iter().enumerate() {
            used += Duration::from_millis(*period);
            if watch.work_is_over(used) {
                trims.push(look);
                used += Duration::from_millis(trim);
                watch.trimmed(used);
            }
        }
        trims
    }

    #[test]
    fn one_trim_follows_the_end_of_work() {
        assert_eq!(trims(&[0, 900, 4000, 700, 0, 0, 0], 1), [4]);
        assert_eq!(trims(&[0, 500, 3, 0, 0, 500, 9, 0], 1), [2, 6]);
    }

    #[test]
    fn a_busy_or_unused_process_is_left_alone() {
        assert_eq!(trims(&[10; 100], 1), []);
        assert_eq!(trims(&[0; 100], 1), []);
    }

    #[test]
    fn small_work_adds_up_to_a_trim() {
        assert_eq!(trims(&[4; 9], 1), [2, 5, 8]);
    }

    #[test]
    fn a_long_trim_is_no_work_of_its_own() {
        assert_eq!(trims(&[500, 0, 0, 0, 0], 300), [1]);
    }
}
