//! Fixed-capacity circular history buffer with zero reallocations after creation.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RingBuffer<T> {
    data: Vec<T>,
    capacity: usize,
    head: usize,
    len: usize,
}

impl<T: Copy + Default> RingBuffer<T> {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            data: vec![T::default(); cap],
            capacity: cap,
            head: 0,
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, value: T) {
        self.data[self.head] = value;
        self.head = (self.head + 1) % self.capacity;
        if self.len < self.capacity {
            self.len += 1;
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn last(&self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            let idx = if self.head == 0 {
                self.capacity - 1
            } else {
                self.head - 1
            };
            Some(self.data[idx])
        }
    }

    /// Iterates values from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        let start = if self.len < self.capacity {
            0
        } else {
            self.head
        };
        (0..self.len).map(move |i| self.data[(start + i) % self.capacity])
    }

    pub fn to_vec(&self) -> Vec<T> {
        self.iter().collect()
    }

    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_wraps_oldest_to_newest() {
        let mut rb = RingBuffer::new(4);
        rb.push(10.0_f32);
        rb.push(20.0);
        rb.push(30.0);
        assert_eq!(rb.to_vec(), vec![10.0, 20.0, 30.0]);
        assert_eq!(rb.last(), Some(30.0));

        rb.push(40.0);
        rb.push(50.0);
        rb.push(60.0);
        assert_eq!(rb.len(), 4);
        assert_eq!(rb.to_vec(), vec![30.0, 40.0, 50.0, 60.0]);
        assert_eq!(rb.last(), Some(60.0));
    }
}
