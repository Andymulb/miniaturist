//! Connected places in a picture.

/// Groups of neighbouring pixels of the same kind, each as a list of pixels. Pixels without a kind belong to none.
pub fn regions<T: PartialEq>(width: usize, kinds: &[Option<T>]) -> Vec<Vec<usize>> {
    let mut seen: Vec<bool> = kinds.iter().map(Option::is_none).collect();
    let mut regions = Vec::new();
    for first in 0..kinds.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut region = vec![first];
        let mut next = 0;
        while let Some(&i) = region.get(next) {
            next += 1;
            let (x, y) = (i % width, i / width);
            for (is_there, neighbour) in [
                (x > 0, i.wrapping_sub(1)),
                (x + 1 < width, i + 1),
                (y > 0, i.wrapping_sub(width)),
                (i + width < kinds.len(), i + width),
            ] {
                if is_there && !seen[neighbour] && kinds[neighbour] == kinds[first] {
                    seen[neighbour] = true;
                    region.push(neighbour);
                }
            }
        }
        regions.push(region);
    }
    regions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_neighbours_of_the_same_kind_belong_together() {
        let kinds: Vec<_> =
            "aab.\n..b.\na.bb".lines().flat_map(str::chars).map(|c| (c != '.').then_some(c)).collect();
        let mut found = regions(4, &kinds);
        found.iter_mut().for_each(|region| region.sort());
        assert_eq!(found, [vec![0, 1], vec![2, 6, 10, 11], vec![8]]);
        assert!(regions::<()>(1, &[]).is_empty());
    }
}
