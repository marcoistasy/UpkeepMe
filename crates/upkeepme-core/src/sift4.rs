//! Sift4's `SimplestDistance`, ported from
//! `ref/bcu/source/KlocTools/Tools/Sift4.cs` (BCU,
//! Apache-2.0). Only the simplest variant is used: BCU's
//! `ApplicationEntryTools.CompareStrings` calls it with
//! `maxOffset = 3`. BCU indexes UTF-16 code units; this
//! port indexes Unicode scalar values, so an astral
//! character counts once here and twice there. The
//! algorithm itself, including its `Math.Max` cursor
//! reset (the transposition-aware variant uses `Math.Min`),
//! is unchanged.

/// The edit distance between `a` and `b`, as BCU's
/// `Sift4.SimplestDistance(a, b, 3)` computes it.
pub fn simplest_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (l1, l2) = (a.len(), b.len());
    if l1 == 0 {
        return l2;
    }
    if l2 == 0 {
        return l1;
    }
    let mut c1: isize = 0;
    let mut c2: isize = 0;
    let mut lcss: usize = 0;
    let mut local_cs: usize = 0;
    while (c1 as usize) < l1 && (c2 as usize) < l2 {
        if a[c1 as usize] == b[c2 as usize] {
            local_cs += 1;
        } else {
            lcss += local_cs;
            local_cs = 0;
            if c1 != c2 {
                let max = c1.max(c2);
                c1 = max;
                c2 = max;
            }
            let mut i: isize = 0;
            while i < 3 && ((c1 + i) as usize) < l1 && ((c2 + i) as usize) < l2 {
                if ((c1 + i) as usize) < l1 && a[(c1 + i) as usize] == b[c2 as usize] {
                    c1 += i - 1;
                    c2 -= 1;
                    break;
                }
                if ((c2 + i) as usize) < l2 && a[c1 as usize] == b[(c2 + i) as usize] {
                    c1 -= 1;
                    c2 += i - 1;
                    break;
                }
                i += 1;
            }
        }
        c1 += 1;
        c2 += 1;
    }
    lcss += local_cs;
    l1.max(l2) - lcss
}
