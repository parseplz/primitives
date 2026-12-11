use crate::version::Version;
use bytes::{Buf, buf::Chain};
use one::OneHeader;
use std::{
    io::IoSlice,
    str::{self},
};
use two::Header;
pub mod one;
pub mod two;

use bytes::BytesMut;

use crate::abnf::CRLF;

pub trait Hmap {
    fn key_as_ref(&self) -> &[u8];

    fn value_as_ref(&self) -> &[u8];

    fn change_key(&mut self, key: &[u8]);

    fn change_value(&mut self, value: &[u8]);

    fn clear(&mut self);

    fn len(&self) -> usize;

    fn truncate_value(&mut self, pos: usize);

    fn is_empty(&self) -> bool;
}

pub trait HeaderStr {
    fn key_as_str(&self) -> Option<&str>;

    fn value_as_str(&self) -> Option<&str>;
}

pub trait HeaderVersion {
    fn version(&self) -> Version;

    fn is_one_one(&self) -> bool;

    fn is_two(&self) -> bool;
}

pub type OneHeaderMap = HMap<OneHeader>;
pub type HeaderMap = HMap<Header>;

#[derive(Clone, Eq, Debug, PartialEq)]
pub struct HMap<T> {
    entries: Vec<T>,
}

impl Default for HeaderMap {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for OneHeaderMap {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, T> HMap<T>
where
    T: Hmap,
{
    pub fn new() -> Self {
        Self::with_capacity(16)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        HMap {
            entries: Vec::with_capacity(capacity),
        }
    }

    pub fn insert<K, V>(&mut self, key: K, value: V)
    where
        T: From<(K, V)>,
    {
        self.entries.push(T::from((key, value)));
    }

    pub fn extend<I>(&mut self, to_add: I)
    where
        I: IntoIterator<Item = T>,
    {
        self.entries.extend(to_add);
    }

    pub fn find_position_all<F>(&self, mut f: F) -> impl Iterator<Item = &T>
    where
        F: FnMut(&T) -> bool,
    {
        self.entries.iter().filter(move |h| f(h))
    }

    pub fn find_position_all_mut<F>(
        &'a mut self,
        mut f: F,
    ) -> impl Iterator<Item = &'a mut T> + 'a
    where
        F: FnMut(&T) -> bool + 'a,
    {
        self.entries.iter_mut().filter_map(move |h| f(h).then_some(h))
    }

    pub fn find_position<F>(&self, f: F) -> Option<usize>
    where
        F: FnMut(&T) -> bool,
    {
        self.entries.iter().position(f)
    }

    // ---------- Entire header
    // ----- find
    pub fn header_position_all<K>(
        &self,
        to_find_hdr: K,
    ) -> impl Iterator<Item = &T>
    where
        T: From<K>,
    {
        let to_find: T = to_find_hdr.into();
        self.find_position_all(move |h| {
            h.key_as_ref().eq_ignore_ascii_case(to_find.key_as_ref())
                && h.value_as_ref()
                    .eq_ignore_ascii_case(to_find.value_as_ref())
        })
    }

    pub fn header_position_all_mut<K>(
        &'a mut self,
        to_find_hdr: K,
    ) -> impl Iterator<Item = &'a mut T> + 'a
    where
        T: From<K>,
    {
        let to_find: T = to_find_hdr.into();
        self.find_position_all_mut(move |h| {
            h.key_as_ref().eq_ignore_ascii_case(to_find.key_as_ref())
                && h.value_as_ref()
                    .eq_ignore_ascii_case(to_find.value_as_ref())
        })
    }

    pub fn header_position<K>(&self, to_find_hdr: K) -> Option<usize>
    where
        T: From<K>,
    {
        let to_find: T = to_find_hdr.into();
        self.find_position(|h| {
            h.key_as_ref().eq_ignore_ascii_case(to_find.key_as_ref())
                && h.value_as_ref()
                    .eq_ignore_ascii_case(to_find.value_as_ref())
        })
    }

    pub fn has_header<H>(&self, hdr: H) -> bool
    where
        T: From<H>,
    {
        self.header_position(hdr).is_some()
    }

    // ----- update
    // old : Content-Length: 20
    // new : Content-Length: 10
    pub fn update_header_all<K>(&'a mut self, old: K, new: K) -> bool
    where
        T: From<K>,
    {
        let mut result = false;
        let new = T::from(new);

        for h in self.header_position_all_mut(old) {
            result = true;
            h.change_key(new.key_as_ref());
            h.change_value(new.value_as_ref());
        }
        result
    }

    pub fn update_header<K>(&mut self, old: K, new: K) -> bool
    where
        T: From<K>,
    {
        let mut result = false;
        let new_hdr = T::from(new);
        if let Some(index) = self.header_position(old) {
            result = true;
            self.entries[index].change_key(new_hdr.key_as_ref());
            self.entries[index].change_value(new_hdr.value_as_ref());
        }
        result
    }

    // ----- remove
    pub fn remove_header_multiple_positions<U>(&mut self, positions: U) -> bool
    where
        U: Iterator<Item = usize>,
    {
        let mut result = false;
        for index in positions {
            result = true;
            self.entries[index].clear();
        }
        result
    }

    pub fn remove_header_all<K>(&'a mut self, to_remove: K) -> bool
    where
        T: From<K>,
    {
        let mut result = false;
        for entries in self.header_position_all_mut(to_remove) {
            result = true;
            entries.clear()
        }
        result
    }

    pub fn remove_header<K>(&mut self, to_remove: K) -> bool
    where
        T: From<K>,
    {
        let mut result = false;
        if let Some(index) = self.header_position(to_remove) {
            result = true;
            self.entries[index].clear();
        }

        result
    }

    pub fn remove_header_on_position(&mut self, pos: usize) {
        self.entries[pos].clear();
    }

    // ---------- Key
    // ----- find
    pub fn header_key_position_all<K>(
        &self,
        key: K,
    ) -> impl Iterator<Item = &T>
    where
        K: AsRef<[u8]>,
    {
        self.find_position_all(move |h| {
            h.key_as_ref().eq_ignore_ascii_case(key.as_ref())
        })
    }

    pub fn header_key_position_all_mut<K>(
        &'a mut self,
        key: K,
    ) -> impl Iterator<Item = &'a mut T> + 'a
    where
        K: AsRef<[u8]> + 'a,
    {
        self.find_position_all_mut(move |h| {
            h.key_as_ref().eq_ignore_ascii_case(key.as_ref())
        })
    }

    pub fn header_key_position<K>(&self, key: K) -> Option<usize>
    where
        K: AsRef<[u8]> + 'a,
    {
        self.find_position(|h| {
            h.key_as_ref().eq_ignore_ascii_case(key.as_ref())
        })
    }

    pub fn has_key<K>(&self, key: K) -> bool
    where
        K: AsRef<[u8]> + 'a,
    {
        self.header_key_position(key).is_some()
    }

    // ----- key -> value
    pub fn value_of_key<K>(&self, key: K) -> Option<&[u8]>
    where
        K: AsRef<[u8]> + 'a,
    {
        self.find_position(|h| {
            h.key_as_ref().eq_ignore_ascii_case(key.as_ref())
        })
        .map(|pos| self.entries[pos].value_as_ref())
    }

    // ----- update
    pub fn update_header_key_all<K>(
        &'a mut self,
        old_key: K,
        new_key: K,
    ) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        for entry in self.header_key_position_all_mut(old_key) {
            result = true;
            entry.change_key(new_key.as_ref());
        }
        result
    }

    pub fn update_header_key<K>(&mut self, old_key: K, new_key: K) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        if let Some(pos) = self.header_key_position(old_key) {
            result = true;
            self.entries[pos].change_key(new_key.as_ref());
        }
        result
    }

    pub fn update_header_value_on_key_all<K>(
        &mut self,
        key: K,
        value: K,
    ) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        for entry in self.header_key_position_all_mut(key) {
            result = true;
            entry.change_value(value.as_ref());
        }
        result
    }

    pub fn update_header_value_on_key<K>(&mut self, key: K, value: K) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        if let Some(pos) = self.header_key_position(key) {
            result = true;
            self.entries[pos].change_value(value.as_ref());
        }
        result
    }

    // remove
    pub fn remove_header_on_key_all<K>(&mut self, key: K) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        for entry in self.header_key_position_all_mut(key) {
            result = true;
            entry.clear();
        }
        result
    }

    pub fn remove_header_on_key<K>(&mut self, key: K) -> bool
    where
        K: AsRef<[u8]>,
    {
        let mut result = false;
        if let Some(pos) = self.header_key_position(key) {
            result = true;
            self.entries[pos].clear();
        }
        result
    }

    // ---------- value
    // ------ update
    pub fn update_header_value_on_position<K>(&mut self, pos: usize, value: K)
    where
        K: AsRef<[u8]>,
    {
        self.entries[pos].change_value(value.as_ref());
    }

    pub fn update_header_value_on_position_multiple_values(
        &mut self,
        pos: usize,
        values: impl Iterator<Item: AsRef<[u8]>>,
    ) {
        let mut buf = BytesMut::new();
        let mut first = true;
        for value in values {
            if !first {
                buf.extend_from_slice(", ".as_bytes());
            }
            first = false;
            buf.extend_from_slice(value.as_ref());
        }
        self.entries[pos].change_value(buf.as_ref());
    }

    pub fn truncate_header_value_at_position<V>(
        &mut self,
        pos: usize,
        truncate_at: V,
    ) where
        V: AsRef<str>,
    {
        let value = self.entries[pos].value_as_ref();

        let Some(mut index) = value
            .windows(truncate_at.as_ref().len())
            .position(|window| window == truncate_at.as_ref().as_bytes())
        else {
            return;
        };

        for (i, &byte) in value[..index].iter().enumerate().rev() {
            if byte == b' ' || byte == b',' {
                index = i;
            } else {
                break;
            }
        }

        self.entries[pos].truncate_value(index);
    }

    /// Returns true if any header whose key matches `key` contains `token`
    /// (ASCII case-insensitive) in its comma-separated value list.
    pub fn has_value_token_on_key<K, V>(&self, key: K, token: V) -> bool
    where
        K: AsRef<[u8]>,
        V: AsRef<[u8]>,
    {
        let token = token.as_ref().trim_ascii();
        !token.is_empty()
            && self
                .header_key_position_all(key)
                .any(|h| value_has_token(h.value_as_ref(), token))
    }

    /// Removes every occurrence of `token` (ASCII case-insensitive) from the
    /// comma-separated value of every header whose key matches `key`.
    /// A header left with no tokens is cleared. Returns true if anything was removed.
    pub fn remove_value_token_on_key_all<K, V>(
        &mut self,
        key: K,
        token: V,
    ) -> bool
    where
        K: AsRef<[u8]>,
        V: AsRef<[u8]>,
    {
        let token = token.as_ref().trim_ascii();
        if token.is_empty() {
            return false;
        }

        let mut found = false;
        let mut out = Vec::new(); // no allocation until a header actually matches

        for h in self.header_key_position_all_mut(key) {
            let v = h.value_as_ref();
            if !value_has_token(v, token) {
                continue;
            }
            found = true;

            out.clear();
            for t in v.split(|&b| b == b',') {
                let t = t.trim_ascii();
                if t.is_empty() || t.eq_ignore_ascii_case(token) {
                    continue;
                }
                if !out.is_empty() {
                    out.extend_from_slice(b", ");
                }
                out.extend_from_slice(t);
            }

            if out.is_empty() {
                h.clear();
            } else {
                h.change_value(&out);
            }
        }

        found
    }

    // ----- Misc
    pub fn len(&self) -> usize {
        self.entries.iter().fold(0, |total, entry| total + entry.len())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.into_iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.into_iter()
    }
}

fn value_has_token(value: &[u8], token: &[u8]) -> bool {
    value
        .split(|&b| b == b',')
        .any(|t| t.trim_ascii().eq_ignore_ascii_case(token))
}

impl OneHeaderMap {
    pub fn as_chain(&self) -> HmapBuf<'_> {
        HmapBuf::new(&self.entries)
    }
}

pub struct HmapBuf<'a> {
    iter: std::slice::Iter<'a, OneHeader>,
    current_chain: Chain<&'a [u8], &'a [u8]>,
}

impl<'a> HmapBuf<'a> {
    pub fn new(headers: &'a [OneHeader]) -> Self {
        let mut iter = headers.iter();
        let current_chain = iter
            .next()
            .map(|h| h.as_chain())
            .unwrap_or_else(|| (&[][..]).chain(&[][..]));

        let mut curr = Self {
            iter,
            current_chain,
        };
        curr.skip_empty();
        curr
    }

    fn skip_empty(&mut self) {
        while !self.current_chain.has_remaining() {
            if let Some(next) = self.iter.next() {
                self.current_chain = next.as_chain();
            } else {
                break;
            }
        }
    }
}

impl<'a> Buf for HmapBuf<'a> {
    fn remaining(&self) -> usize {
        self.current_chain.remaining()
            + self.iter.as_slice().iter().map(|h| h.len()).sum::<usize>()
    }

    fn chunk(&self) -> &[u8] {
        self.current_chain.chunk()
    }

    fn advance(&mut self, mut cnt: usize) {
        while cnt > 0 {
            let rem = self.current_chain.remaining();

            if rem > cnt {
                self.current_chain.advance(cnt);
                return;
            } else {
                self.current_chain.advance(rem);
                cnt -= rem;
                if let Some(next) = self.iter.next() {
                    self.current_chain = next.as_chain();
                } else if cnt > 0 {
                    panic!("advance past end of stream");
                }
            }
        }
        self.skip_empty();
    }

    fn chunks_vectored<'b>(&'b self, dst: &mut [IoSlice<'b>]) -> usize {
        let mut n = self.current_chain.chunks_vectored(dst);
        for h in self.iter.as_slice() {
            for part in [h.key_bytes(), h.value_bytes()] {
                if n == dst.len() {
                    return n;
                }
                if !part.is_empty() {
                    dst[n] = IoSlice::new(part);
                    n += 1;
                }
            }
        }
        n
    }
}

impl From<BytesMut> for HMap<OneHeader> {
    fn from(mut input: BytesMut) -> Self {
        let mut entries = Vec::new();
        while !input.is_empty() {
            let crlf_index =
                input.windows(2).position(|b| b == CRLF).unwrap_or(0);
            let header = input.split_to(crlf_index + 2);
            entries.push(OneHeader::from(header))
        }
        HMap {
            entries,
        }
    }
}

impl HMap<OneHeader> {
    pub fn into_bytes(mut self) -> BytesMut {
        let mut buf =
            self.entries.pop().map(|h| h.into_bytes()).unwrap_or_default();
        for header in self.entries.into_iter().rev() {
            let mut data = header.into_bytes();
            data.unsplit(buf);
            buf = data;
        }
        buf
    }
}

impl From<HMap<OneHeader>> for HMap<Header> {
    fn from(one: HMap<OneHeader>) -> Self {
        let entries = one
            .entries
            .into_iter()
            .filter_map(|h| {
                if !h.is_empty() {
                    Some(Header::from(h))
                } else {
                    None
                }
            })
            .collect();
        HMap {
            entries,
        }
    }
}

impl From<HMap<Header>> for HMap<OneHeader> {
    fn from(two: HMap<Header>) -> Self {
        let entries = two
            .entries
            .into_iter()
            .filter_map(|h| {
                if !h.is_empty() {
                    Some(OneHeader::from(h))
                } else {
                    None
                }
            })
            .collect();
        HMap {
            entries,
        }
    }
}

impl<'a, T> IntoIterator for &'a HMap<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut HMap<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter_mut()
    }
}

impl<T: Hmap> IntoIterator for HMap<T> {
    type Item = T;
    type IntoIter = std::iter::Filter<std::vec::IntoIter<T>, fn(&T) -> bool>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter().filter(|h| !h.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use crate::body_headers::content_encoding::ContentEncoding;

    use super::*;
    use bytes::Bytes;

    fn build_input() -> BytesMut {
        let input = "Host: localhost\r\n\
                     Content-Length: 20\r\n\
                     Content-type: application/json\r\n\
                     Transfer-encoding: chunked\r\n\
                     Content-Length:20\r\n\
                     Content-Type:application/json\r\n\
                     Content-encoding: gzip\r\n\
                     Content-Length:20\r\n\
                     Content-Type:application/json\r\n\
                     Trailer: Some\r\n\
                     Connection: keep-alive\r\n\
                     X-custom-header: somevalue\r\n";
        BytesMut::from(input)
    }

    fn build_from_two_verifier() -> HMap<OneHeader> {
        let input = "host: localhost\r\n\
                     content-length: 20\r\n\
                     content-type: application/json\r\n\
                     transfer-encoding: chunked\r\n\
                     content-length: 20\r\n\
                     content-type: application/json\r\n\
                     content-encoding: gzip\r\n\
                     content-length: 20\r\n\
                     content-type: application/json\r\n\
                     trailer: Some\r\n\
                     connection: keep-alive\r\n\
                     x-custom-header: somevalue\r\n";
        HMap::from(BytesMut::from(input))
    }

    fn build_test_one() -> HMap<OneHeader> {
        HMap::from(build_input())
    }

    fn build_test_two() -> HMap<Header> {
        build_test_one().into()
    }

    #[test]
    fn test_hmap_one_insert() {
        let mut map: HMap<OneHeader> = HMap::new();
        map.insert("key: ", "value\r\n");
        assert_eq!(map.entries.len(), 1);
        assert_eq!(map.entries[0].key_as_ref(), b"key");
        assert_eq!(map.entries[0].value_as_ref(), b"value");
        let size: usize = map.iter().map(|s: &OneHeader| s.len()).sum();
        assert_eq!(size, 12);
    }

    #[test]
    fn test_hmap_two_insert() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(Bytes::from("key"), Bytes::from("value"));
        assert_eq!(map.entries.len(), 1);
        assert_eq!(map.entries[0].key_as_ref(), b"key");
        assert_eq!(map.entries[0].value_as_ref(), b"value");
        let size: usize = map.iter().map(|s: &Header| s.len()).sum();
        assert_eq!(size, 8);
    }

    #[test]
    fn test_hmap_one_extend() {
        let mut map: HMap<OneHeader> = HMap::new();
        map.insert("key: ", "value\r\n");

        let mut to_extend: HMap<OneHeader> = HMap::new();
        to_extend.insert("key2: ", "value2\r\n");
        map.extend(to_extend);
        assert_eq!(map.entries.len(), 2);
        assert_eq!(map.entries[0].key_as_ref(), b"key");
        assert_eq!(map.entries[0].value_as_ref(), b"value");
        assert_eq!(map.entries[1].key_as_ref(), b"key2");
        assert_eq!(map.entries[1].value_as_ref(), b"value2");
    }

    #[test]
    fn test_hmap_two_extend() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(Bytes::from("key"), Bytes::from("value"));

        let mut to_extend: HMap<Header> = HMap::new();
        to_extend.insert(Bytes::from("key2"), Bytes::from("value2"));
        map.extend(to_extend);
        assert_eq!(map.entries.len(), 2);
        assert_eq!(map.entries[0].key_as_ref(), b"key");
        assert_eq!(map.entries[0].value_as_ref(), b"value");
        assert_eq!(map.entries[1].key_as_ref(), b"key2");
        assert_eq!(map.entries[1].value_as_ref(), b"value2");
    }

    // ---------- Entire Header
    // ----- find
    #[test]
    fn test_hmap_find_header_pos_one() {
        let map = build_test_one();
        let _key = "Content-Length: 20";
        let result = map.header_position("content-length: 20");
        assert_eq!(result, Some(1));
    }

    #[test]
    fn test_hmap_find_header_pos_two() {
        let map = build_test_two();
        let _key = "Content-Length: 20";
        let result = map.header_position("content-length: 20");
        assert_eq!(result, Some(1));
    }

    #[test]
    fn test_hmap_has_header_one() {
        let map = build_test_one();
        let _key = "Content-Length: 20";
        assert!(map.has_header("content-length: 20"));
        assert!(map.has_header(("content-length", "20")));
    }

    #[test]
    fn test_hmap_has_header_two() {
        let map = build_test_two();
        let _key = "Content-Length: 20";
        assert!(map.has_header("content-length: 20"));
        assert!(map.has_header(("content-length", "20")));
    }

    // ----- update
    #[test]
    fn test_hmap_update_header_all_one() {
        let input = build_input();
        let input_range = input.as_ptr_range();
        let mut map = HMap::from(input);
        let old = "Content-Length: 20";
        let new = "Content-Length: 10";
        let result = map.update_header_all(old, new);
        assert!(result);
        let result = map.into_bytes();
        let verify = "Host: localhost\r\n\
                     Content-Length: 10\r\n\
                     Content-type: application/json\r\n\
                     Transfer-encoding: chunked\r\n\
                     Content-Length:10\r\n\
                     Content-Type:application/json\r\n\
                     Content-encoding: gzip\r\n\
                     Content-Length:10\r\n\
                     Content-Type:application/json\r\n\
                     Trailer: Some\r\n\
                     Connection: keep-alive\r\n\
                     X-custom-header: somevalue\r\n";
        assert_eq!(result, verify);
        let result_range = result.as_ptr_range();
        assert_eq!(input_range, result_range);
    }

    #[test]
    fn test_hmap_update_header_one() {
        let input = build_input();
        let input_range = input.as_ptr_range();
        let mut map = HMap::from(input);
        let old = "Content-Length: 20";
        let new = "Content-Length: 10";
        let result = map.update_header(old, new);
        assert!(result);
        let result = map.into_bytes();
        let verify = "Host: localhost\r\n\
                     Content-Length: 10\r\n\
                     Content-type: application/json\r\n\
                     Transfer-encoding: chunked\r\n\
                     Content-Length:20\r\n\
                     Content-Type:application/json\r\n\
                     Content-encoding: gzip\r\n\
                     Content-Length:20\r\n\
                     Content-Type:application/json\r\n\
                     Trailer: Some\r\n\
                     Connection: keep-alive\r\n\
                     X-custom-header: somevalue\r\n";
        assert_eq!(result, verify);
        let result_range = result.as_ptr_range();
        assert_eq!(input_range, result_range);
    }

    #[test]
    fn test_hmap_update_header_all_two() {
        let mut map = build_test_two();
        let old = "content-length: 20";
        let new = "content-length: 10";
        let result = map.update_header_all(old, new);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_value(b"10");
        verify.entries[4].change_value(b"10");
        verify.entries[7].change_value(b"10");
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_two() {
        let mut map = build_test_two();
        let old = "Content-length: 20";
        let new = "content-length: 10";
        let result = map.update_header(old, new);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_value(b"10");
        assert_eq!(map, verify);
    }

    // remove
    #[test]
    fn test_hmap_remove_header_multiple_positions_one() {
        let mut map = build_test_one();
        let result =
            map.remove_header_multiple_positions([2, 5, 8].into_iter());
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[2].clear();
        verify.entries[5].clear();
        verify.entries[8].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_multiple_positions_two() {
        let mut map = build_test_two();
        let result =
            map.remove_header_multiple_positions([2, 5, 8].into_iter());
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[2].clear();
        verify.entries[5].clear();
        verify.entries[8].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_all_one() {
        let mut map = build_test_one();
        let to_remove = "Content-Type: application/json";
        let result = map.remove_header_all(to_remove);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[2].clear();
        verify.entries[5].clear();
        verify.entries[8].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_all_two() {
        let mut map = build_test_two();
        let to_remove = "Content-Type: application/json";
        let result = map.remove_header_all(to_remove);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[2].clear();
        verify.entries[5].clear();
        verify.entries[8].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_one() {
        let mut map = build_test_one();
        let to_remove = "Content-Length: 20";
        let result = map.remove_header(to_remove);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_two() {
        let mut map = build_test_two();
        let to_remove = "Content-Length: 20";
        let result = map.remove_header(to_remove);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_on_position_one() {
        let mut map = build_test_one();
        map.remove_header_on_position(0);
        map.remove_header_on_position(2);
        map.remove_header_on_position(4);
        map.remove_header_on_position(6);
        map.remove_header_on_position(8);
        map.remove_header_on_position(10);
        let result = map.into_bytes();
        let verify = "Content-Length: 20\r\n\
                     Transfer-encoding: chunked\r\n\
                     Content-Type:application/json\r\n\
                     Content-Length:20\r\n\
                     Trailer: Some\r\n\
                     X-custom-header: somevalue\r\n";
        assert_eq!(result, verify);
    }

    #[test]
    fn test_hmap_remove_header_on_position_two() {
        let mut map = build_test_two();
        for i in (0..12).step_by(2) {
            map.remove_header_on_position(i);
        }
        let mut verify = build_test_two();
        for i in (0..12).step_by(2) {
            verify.entries[i].clear();
        }
        assert_eq!(map, verify);
    }

    // ---------- Key
    // ------ find
    #[test]
    fn test_hmap_header_key_position_one() {
        let map = build_test_one();
        let key = "Content-Type";
        let result = map.header_key_position(key);
        assert_eq!(result, Some(2));
    }

    #[test]
    fn test_hmap_header_key_value_of_key_one() {
        let map = build_test_one();
        let result = map.value_of_key("Content-Type");
        let verify = "application/json";
        assert_eq!(result, Some(verify.as_bytes()));
    }

    #[test]
    fn test_hmap_header_key_position_two() {
        let map = build_test_two();
        let key = "Content-Type";
        let result = map.header_key_position(key);
        assert_eq!(result, Some(2));
    }

    #[test]
    fn test_hmap_header_key_value_of_key_two() {
        let map = build_test_two();
        let result = map.value_of_key("Content-Type");
        let verify = "application/json";
        assert_eq!(result, Some(verify.as_bytes()));
    }

    #[test]
    fn test_hmap_has_key_one() {
        let map = build_test_one();
        let key = "Content-Type";
        let result = map.has_key(key);
        assert!(result);
    }

    #[test]
    fn test_hmap_has_key_two() {
        let map = build_test_two();
        let key = "Content-Type";
        let result = map.has_key(key);
        assert!(result);
    }

    // ----- update
    #[test]
    fn test_hmap_update_header_key_all_one() {
        let mut map = build_test_one();
        let old = "Content-Length";
        let new = "Updated-Content-Length";
        let result = map.update_header_key_all(old, new);
        assert!(result);

        let mut verify = build_test_one();
        verify.entries[1].change_key(new.as_bytes());
        verify.entries[4].change_key(new.as_bytes());
        verify.entries[7].change_key(new.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_key_all_two() {
        let mut map = build_test_two();
        let old = "Content-Length";
        let new = "Updated-Content-Length";
        let result = map.update_header_key_all(old, new);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_key(new.as_bytes());
        verify.entries[4].change_key(new.as_bytes());
        verify.entries[7].change_key(new.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_key_one() {
        let mut map = build_test_one();
        let old = "Content-Length";
        let new = "Updated-Content-Length";
        let result = map.update_header_key(old, new);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].change_key(new.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_key_two() {
        let mut map = build_test_two();
        let old = "Content-Length";
        let new = "Updated-Content-Length";
        let result = map.update_header_key(old, new);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_key(new.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_value_on_key_all_one() {
        let mut map = build_test_one();
        let key = "Content-Length";
        let new_val = "30";
        let result = map.update_header_value_on_key_all(key, new_val);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].change_value(new_val.as_bytes());
        verify.entries[4].change_value(new_val.as_bytes());
        verify.entries[7].change_value(new_val.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_value_on_key_all_two() {
        let mut map = build_test_two();
        let key = "Content-Length";
        let new_val = "30";
        let result = map.update_header_value_on_key_all(key, new_val);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_value(new_val.as_bytes());
        verify.entries[4].change_value(new_val.as_bytes());
        verify.entries[7].change_value(new_val.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_value_on_key_one() {
        let mut map = build_test_one();
        let key = "Content-Length";
        let new_val = "30";
        let result = map.update_header_value_on_key(key, new_val);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].change_value(new_val.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_value_on_key_two() {
        let mut map = build_test_two();
        let key = "Content-Length";
        let new_val = "30";
        let result = map.update_header_value_on_key(key, new_val);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].change_value(new_val.as_bytes());
        assert_eq!(map, verify);
    }

    // ----- remove
    #[test]
    fn test_hmap_remove_header_on_key_all_one() {
        let mut map = build_test_one();
        let key = "Content-Length";
        let result = map.remove_header_on_key_all(key);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].clear();
        verify.entries[4].clear();
        verify.entries[7].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_on_key_all_two() {
        let mut map = build_test_two();
        let key = "Content-Length";
        let result = map.remove_header_on_key_all(key);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].clear();
        verify.entries[4].clear();
        verify.entries[7].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_on_key_one() {
        let mut map = build_test_one();
        let key = "Content-Length";
        let result = map.remove_header_on_key(key);
        assert!(result);
        let mut verify = build_test_one();
        verify.entries[1].clear();
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_remove_header_on_key_two() {
        let mut map = build_test_two();
        let key = "Content-Length";
        let result = map.remove_header_on_key(key);
        assert!(result);
        let mut verify = build_test_two();
        verify.entries[1].clear();
        assert_eq!(map, verify);
    }

    // ---------- value
    // ----- update
    #[test]
    fn test_hmap_update_header_value_on_pos_one() {
        let mut map = build_test_one();
        let pos = 1;
        let val = "30";
        map.update_header_value_on_position(pos, val);
        let mut verify = build_test_one();
        verify.entries[1].change_value(val.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_value_on_pos_two() {
        let mut map = build_test_two();
        let pos = 1;
        let val = "30";
        map.update_header_value_on_position(pos, val);
        let mut verify = build_test_two();
        verify.entries[1].change_value(val.as_bytes());
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_multiple_value_on_pos_one() {
        let mut map = build_test_one();
        let pos = 1;
        let val = ["a", "b", "c"];
        map.update_header_value_on_position_multiple_values(pos, val.iter());
        let mut verify = build_test_one();
        verify.entries[1].change_value(b"a, b, c");
        assert_eq!(map, verify);
    }

    #[test]
    fn test_hmap_update_header_multiple_value_on_pos_two() {
        let mut map = build_test_two();
        let pos = 1;
        let val = ["a", "b", "c"];
        map.update_header_value_on_position_multiple_values(pos, val.iter());
        let mut verify = build_test_two();
        verify.entries[1].change_value(b"a, b, c");
        assert_eq!(map, verify);
    }

    // len
    #[test]
    fn test_hmap_len() {
        let map = build_test_one();
        assert_eq!(map.len(), 288);
        let map = build_test_two();
        assert_eq!(map.len(), 244);
    }

    #[test]
    fn test_header_map_len_small() {
        let data = "a: b\r\n";
        let buf = BytesMut::from(data);
        let header_map = HMap::from(buf);
        assert_eq!(header_map.len(), 6);

        let mut map: HMap<Header> = HMap::new();
        let one = build_test_one();
        for entry in one.entries.into_iter() {
            map.insert(
                Bytes::from(entry.key_as_ref().to_owned()),
                Bytes::from(entry.value_as_ref().to_owned()),
            );
        }
        assert_eq!(header_map.len(), 6);
    }

    // one to two
    #[test]
    fn test_from_one_to_two() {
        let one = build_test_one();
        let two = HMap::<Header>::from(one);
        assert_eq!(two, build_test_two());
    }

    #[test]
    fn test_from_one_to_two_remove_header() {
        let mut one = build_test_one();
        let to_remove = "Content-Length: 20";
        let result = one.remove_header(to_remove);
        assert!(result);
        let two = HMap::<Header>::from(one);
        let mut verify = build_test_two();
        verify.entries.remove(1);
        assert_eq!(two, verify);
    }

    #[test]
    fn test_from_one_to_two_remove_header_all() {
        let mut one = build_test_one();
        let to_remove = "Content-Type: application/json";
        let result = one.remove_header_all(to_remove);
        assert!(result);
        let two = HMap::<Header>::from(one);
        let mut verify = build_test_two();
        verify.entries.remove(2);
        verify.entries.remove(4);
        verify.entries.remove(6);
        assert_eq!(two, verify);
    }

    // two to one
    #[test]
    fn test_from_two_to_one() {
        let two = build_test_two();
        let one = HMap::<OneHeader>::from(two);
        assert_eq!(one, build_from_two_verifier());
    }

    #[test]
    fn test_from_two_to_one_remove_header() {
        let mut two = build_test_two();
        let to_remove = "Content-Length: 20";
        let result = two.remove_header(to_remove);
        assert!(result);
        let one = HMap::<OneHeader>::from(two);
        let mut verify = build_from_two_verifier();
        verify.entries.remove(1);
        assert_eq!(one, verify);
    }

    #[test]
    fn test_from_two_to_one_remove_header_all() {
        let mut two = build_test_two();
        let to_remove = "Content-Type: application/json";
        let result = two.remove_header_all(to_remove);
        assert!(result);
        let one = HMap::<OneHeader>::from(two);
        let mut verify = build_from_two_verifier();
        verify.entries.remove(2);
        verify.entries.remove(4);
        verify.entries.remove(6);
        assert_eq!(one, verify);
    }

    #[test]
    fn test_empty() {
        let map = HMap::<Header>::new();
        assert!(map.is_empty());
        let map = HMap::<OneHeader>::new();
        assert!(map.is_empty());
    }

    #[test]
    fn test_header_map_truncate_header_values_single_one() {
        let data = "Header: a\r\n\r\n";
        let buf = BytesMut::from(data);
        let mut header_map = OneHeaderMap::from(buf);
        header_map.truncate_header_value_at_position(0, "a");
        let result = header_map.into_bytes();
        assert_eq!(result, "Header: \r\n\r\n");
    }

    #[test]
    fn test_header_map_truncate_header_values_single_two() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(Bytes::from("Header"), Bytes::from("a"));
        map.truncate_header_value_at_position(0, "a");

        let mut verify: HMap<Header> = HMap::new();
        verify.insert(Bytes::from("Header"), Bytes::from(""));
        assert_eq!(map, verify);
    }

    #[test]
    fn test_header_map_truncate_header_values_one() {
        let data = "Header: a,  b,c\r\n\r\n";
        let buf = BytesMut::from(data);
        let mut header_map = OneHeaderMap::from(buf);
        header_map.truncate_header_value_at_position(0, "c");
        let result = header_map.into_bytes();
        assert_eq!(result, "Header: a,  b\r\n\r\n");

        let mut header_map = OneHeaderMap::from(result);
        header_map.truncate_header_value_at_position(0, "b");
        let result = header_map.into_bytes();
        assert_eq!(result, "Header: a\r\n\r\n");
    }

    #[test]
    fn test_header_map_truncate_header_values_two() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(Bytes::from("Header"), Bytes::from("a,  b,c"));
        map.truncate_header_value_at_position(0, "c");

        let mut verify: HMap<Header> = HMap::new();
        verify.insert(Bytes::from("Header"), Bytes::from("a,  b"));
        assert_eq!(map, verify);

        let mut map: HMap<Header> = HMap::new();
        map.insert(Bytes::from("Header"), Bytes::from("a,  b,c"));
        map.truncate_header_value_at_position(0, "b");

        let mut verify: HMap<Header> = HMap::new();
        verify.insert(Bytes::from("Header"), Bytes::from("a"));
        assert_eq!(map, verify);
    }

    #[test]
    fn test_header_map_truncate_header_values_middle_one() {
        let data = "Content-Encoding: gzip, deflate, br\r\n\r\n";
        let buf = BytesMut::from(data);
        let mut header_map = OneHeaderMap::from(buf);
        header_map
            .truncate_header_value_at_position(0, ContentEncoding::Deflate);
        let result = header_map.into_bytes();
        assert_eq!(result, "Content-Encoding: gzip\r\n\r\n");
    }

    #[test]
    fn test_header_map_truncate_header_values_middle_two() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(
            Bytes::from("Content-Encoding"),
            Bytes::from("gzip, deflate, br"),
        );
        map.truncate_header_value_at_position(0, ContentEncoding::Gzip);
        let mut verify: HMap<Header> = HMap::new();
        verify.insert(Bytes::from("Content-Encoding"), Bytes::from(""));
        assert_eq!(map, verify);
    }

    #[test]
    fn test_header_map_truncate_header_values_all_one() {
        let data = "Content-Encoding: gzip, deflate, br\r\n\r\n";
        let buf = BytesMut::from(data);
        let mut header_map = OneHeaderMap::from(buf);
        header_map.truncate_header_value_at_position(0, ContentEncoding::Gzip);
        let result = header_map.into_bytes();
        assert_eq!(result, "Content-Encoding: \r\n\r\n");
    }

    #[test]
    fn test_header_map_truncate_header_values_all_two() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(
            Bytes::from("Content-Encoding"),
            Bytes::from("gzip, deflate, br"),
        );
        map.truncate_header_value_at_position(0, ContentEncoding::Gzip);
        let mut verify: HMap<Header> = HMap::new();
        verify.insert(Bytes::from("Content-Encoding"), Bytes::from(""));
        assert_eq!(map, verify);
    }

    #[test]
    fn test_header_map_truncate_header_values_no_match_one() {
        let data = "Content-Encoding: gzip, deflate, br\r\n\r\n";
        let buf = BytesMut::from(data);
        let mut header_map = OneHeaderMap::from(buf);
        header_map.truncate_header_value_at_position(0, "invalid");
        let result = header_map.into_bytes();
        assert_eq!(result, "Content-Encoding: gzip, deflate, br\r\n\r\n");
    }

    #[test]
    fn test_header_map_truncate_header_values_no_match_two() {
        let mut map: HMap<Header> = HMap::new();
        map.insert(
            Bytes::from("Content-Encoding"),
            Bytes::from("gzip, deflate, br"),
        );
        map.truncate_header_value_at_position(0, "invalid");
        let mut verify: HMap<Header> = HMap::new();
        verify.insert(
            Bytes::from("Content-Encoding"),
            Bytes::from("gzip, deflate, br"),
        );
        assert_eq!(map, verify);
    }

    #[test]
    fn test_one_header_map_chain() {
        let one = build_test_one();
        let mut chain = one.as_chain();
        let result = chain.copy_to_bytes(chain.remaining());
        assert_eq!(result, one.into_bytes());
    }

    #[test]
    fn test_one_header_map_chain_empty() {
        let one = OneHeaderMap::default(); // crlf only
        let mut chain = one.as_chain();
        let result = chain.copy_to_bytes(chain.remaining());
        assert_eq!(result, one.into_bytes());
    }

    #[test]
    fn test_one_header_map_chain_cleared() {
        let mut one = OneHeaderMap::default();
        one.insert("key", "value");
        one.insert("key", "value");
        one.insert("key", "value");
        one.entries[1].clear();
        let mut chain = one.as_chain();
        let result = chain.copy_to_bytes(chain.remaining());
        assert_eq!(result, one.into_bytes()); // CRLF only
    }

    #[test]
    fn test_all_entries_cleared() {
        let mut one = OneHeaderMap::default();
        one.insert("a", "b");
        one.insert("c", "d");
        for entry in &mut one.entries {
            entry.clear();
        }
        let mut chain = one.as_chain();
        let result = chain.copy_to_bytes(chain.remaining());
        assert_eq!(result, one.into_bytes());
        assert!(result.is_empty());
    }

    #[test]
    fn test_consecutive_cleared_entries() {
        let mut one = OneHeaderMap::default();
        one.insert("1", "1");
        one.insert("2", "2");
        one.insert("3", "3");
        one.insert("4", "4");
        one.entries[1].clear();
        one.entries[2].clear();
        let mut chain = one.as_chain();
        let result = chain.copy_to_bytes(chain.remaining());
        let expected = b"1: 1\r\n4: 4\r\n";
        assert_eq!(result, &expected[..]);
    }

    #[test]
    fn test_partial_advance_byte_by_byte() {
        let mut one = OneHeaderMap::default();
        one.insert("a", "b");

        let mut chain = one.as_chain();
        let mut accumulated = bytes::BytesMut::new();

        while chain.remaining() > 0 {
            let chunk = chain.chunk();
            if !chunk.is_empty() {
                accumulated.extend_from_slice(&chunk[0..1]);
                chain.advance(1);
            }
        }

        assert_eq!(accumulated, one.into_bytes());
    }

    #[test]
    fn test_advance_exact_chunk_boundary() {
        let mut one = OneHeaderMap::default();
        one.insert("key", "val");

        let mut chain = one.as_chain();
        let chunk1 = chain.chunk();
        let len1 = chunk1.len();
        chain.advance(len1);

        let chunk2 = chain.chunk();
        assert!(!chunk2.is_empty());
    }

    #[test]
    #[should_panic(expected = "advance past end of stream")]
    fn test_advance_past_end_panics() {
        let one = OneHeaderMap::default();
        let mut chain = one.as_chain();
        chain.advance(chain.remaining() + 1);
    }

    #[test]
    fn test_one_header_map_as_chain_chunks_vectored() {
        let mut one = OneHeaderMap::default();
        for i in 1..=3 {
            one.insert(format!("key{i}"), format!("value{i}"));
        }
        let chain = one.as_chain();
        let mut slices = [std::io::IoSlice::new(&[]); 64];
        let cnt = chain.chunks_vectored(&mut slices);
        assert_eq!(cnt, 6);
        let joined: Vec<u8> =
            slices[..cnt].iter().flat_map(|s| s.iter().copied()).collect();
        assert_eq!(&joined[..], &one.into_bytes()[..]);
    }

    #[test]
    fn test_one_header_map_as_chain_write_vectored_file() -> std::io::Result<()>
    {
        use std::io::{IoSlice, Write};
        let mut one = OneHeaderMap::default();
        for i in 1..=5 {
            one.insert(format!("key{i}"), format!("value{i}"));
        }
        let path = std::env::temp_dir().join("header_plz_vectored_test.txt");
        dbg!(&path);
        let mut f = std::fs::File::create(&path)?;
        let mut chain = one.as_chain();
        while chain.has_remaining() {
            let mut slices = [IoSlice::new(&[]); 64];
            let cnt = chain.chunks_vectored(&mut slices);
            let n = f.write_vectored(&slices[..cnt])?;
            chain.advance(n);
        }
        drop(f);
        let written = std::fs::read(&path)?;
        std::fs::remove_file(&path)?;
        assert_eq!(&written[..], &one.into_bytes()[..]);
        Ok(())
    }

    // Remove token
    use rstest::rstest;

    const KEY: &str = "expect";
    const TOKEN: &str = "100-continue";

    fn two_map(entries: &[(&str, &str)]) -> HMap<Header> {
        let mut map: HMap<Header> = HMap::new();
        for (k, v) in entries {
            map.insert(*k, *v);
        }
        map
    }

    fn strip<T: Hmap>(map: &mut HMap<T>) -> bool {
        map.remove_value_token_on_key_all(KEY, TOKEN)
    }

    #[rstest]
    #[case::only_token("100-continue", true, "")]
    #[case::only_duplicates("100-continue, 100-continue", true, "")]
    #[case::first("100-continue, gzip", true, "gzip")]
    #[case::middle("gzip, 100-continue, br", true, "gzip, br")]
    #[case::last("gzip, 100-continue", true, "gzip")]
    #[case::case_and_whitespace("gzip ,  100-CONTINUE  ,br", true, "gzip, br")]
    #[case::duplicates("100-continue, a, 100-continue", true, "a")]
    #[case::empty_tokens_dropped("a,,100-continue, b", true, "a, b")]
    #[case::not_present("gzip, br", false, "gzip, br")]
    #[case::no_partial_match(
        "100-continued, x-100-continue",
        false,
        "100-continued, x-100-continue"
    )]
    fn test_remove_token_single_header_two(
        #[case] input: &str,
        #[case] removed: bool,
        #[case] expected: &str,
    ) {
        let mut map = two_map(&[(KEY, input)]);
        assert_eq!(strip(&mut map), removed);
        assert_eq!(map.entries[0].value_as_ref(), expected.as_bytes());
        assert_eq!(map.entries[0].is_empty(), removed && expected.is_empty());
    }

    #[rstest]
    #[case::last_token(
        "Host: localhost\r\nExpect: gzip, 100-continue\r\nAccept: */*\r\n",
        true,
        "Host: localhost\r\nExpect: gzip\r\nAccept: */*\r\n"
    )]
    #[case::only_token_removes_line(
        "Host: localhost\r\nExpect: 100-continue\r\nAccept: */*\r\n",
        true,
        "Host: localhost\r\nAccept: */*\r\n"
    )]
    #[case::not_present_unchanged(
        "Expect: gzip\r\nHost: localhost\r\n",
        false,
        "Expect: gzip\r\nHost: localhost\r\n"
    )]
    fn test_remove_token_single_header_one(
        #[case] input: &str,
        #[case] removed: bool,
        #[case] expected: &str,
    ) {
        let mut map = HMap::from(BytesMut::from(input));
        assert_eq!(strip(&mut map), removed);
        assert_eq!(map.into_bytes(), expected);
    }

    #[rstest]
    #[case::only_token("100-continue", true)]
    #[case::first("100-continue, gzip", true)]
    #[case::middle("gzip, 100-continue, br", true)]
    #[case::last("gzip, 100-continue", true)]
    #[case::case_and_whitespace("gzip ,  100-CONTINUE  ,br", true)]
    #[case::not_present("gzip, br", false)]
    #[case::no_partial_match("100-continued, x-100-continue", false)]
    fn test_has_value_token_on_key_two(
        #[case] input: &str,
        #[case] expected: bool,
    ) {
        let map = two_map(&[(KEY, input)]);
        assert_eq!(map.has_value_token_on_key(KEY, TOKEN), expected);
        assert!(!map.has_value_token_on_key(KEY, ""));
    }

    #[test]
    fn test_has_value_token_on_key_one_multiple_headers() {
        let input = "Host: localhost\r\n\
                     Expect: custom\r\n\
                     Expect: gzip, 100-CONTINUE\r\n";
        let map = HMap::from(BytesMut::from(input));
        assert!(map.has_value_token_on_key(KEY, TOKEN));
    }

    #[test]
    fn test_into_iter_skips_removed_one() {
        let mut map = OneHeaderMap::default();
        map.insert("Content-Type", "application/json");
        map.insert("Content-Encoding", "gzip");
        map.insert("Content-Length", "42");

        assert!(map.remove_header_on_key("Content-Encoding"));

        let keys: Vec<Vec<u8>> =
            map.into_iter().map(|h| h.key_as_ref().to_vec()).collect();
        assert_eq!(
            keys,
            vec![b"Content-Type".to_vec(), b"Content-Length".to_vec()]
        );
    }

    #[test]
    fn test_into_iter_skips_removed_two() {
        let mut map = HeaderMap::default();
        map.insert("content-type", "application/json");
        map.insert("content-encoding", "br");
        map.insert("content-length", "42");

        assert!(map.remove_header_on_key("content-encoding"));

        let keys: Vec<Vec<u8>> =
            map.into_iter().map(|h| h.key_as_ref().to_vec()).collect();
        assert_eq!(
            keys,
            vec![b"content-type".to_vec(), b"content-length".to_vec()]
        );
    }
}
