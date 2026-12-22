//! Tab order, the active tab, and recently closed tabs.

#[derive(Debug)]
pub struct Tabs<T> {
    items: Vec<(u32, T)>,
    active: u32,
    next_id: u32,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self { items: Vec::new(), active: 0, next_id: 1 }
    }
}

impl<T> Tabs<T> {
    /// Adds a tab after the active one, or at the end when `at_end`.
    pub fn add(&mut self, tab: T, at_end: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let at = match self.index(self.active) {
            Some(i) if !at_end => i + 1,
            _ => self.items.len(),
        };
        self.items.insert(at, (id, tab));
        if self.items.len() == 1 {
            self.active = id;
        }
        id
    }

    /// Removes a tab. If it was active, its right neighbour (or else the left one) becomes active.
    pub fn remove(&mut self, id: u32) -> Option<T> {
        let i = self.index(id)?;
        let (_, tab) = self.items.remove(i);
        if self.active == id {
            self.active = self.items.get(i).or(self.items.last()).map_or(0, |t| t.0);
        }
        Some(tab)
    }

    pub fn activate(&mut self, id: u32) -> bool {
        let found = self.index(id).is_some();
        if found {
            self.active = id;
        }
        found
    }

    /// Moves a tab to position `to`, clamped to the end.
    pub fn reorder(&mut self, id: u32, to: usize) {
        if let Some(i) = self.index(id) {
            let tab = self.items.remove(i);
            self.items.insert(to.min(self.items.len()), tab);
        }
    }

    /// The id `step` places from the active tab, wrapping around.
    pub fn neighbour(&self, step: isize) -> Option<u32> {
        let i = self.index(self.active)? as isize;
        Some(self.items[(i + step).rem_euclid(self.items.len() as isize) as usize].0)
    }

    pub fn active_id(&self) -> u32 {
        self.active
    }
    pub fn active(&self) -> Option<&T> {
        self.get(self.active)
    }
    pub fn get(&self, id: u32) -> Option<&T> {
        self.iter().find(|t| t.0 == id).map(|t| t.1)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut T> {
        self.items.iter_mut().find(|t| t.0 == id).map(|t| &mut t.1)
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (u32, &T)> + ExactSizeIterator {
        self.items.iter().map(|(id, t)| (*id, t))
    }
    fn index(&self, id: u32) -> Option<usize> {
        self.items.iter().position(|t| t.0 == id)
    }
}

#[cfg(test)]
mod tests {
    use super::Tabs;

    #[test]
    fn order_and_activation() {
        let mut t = Tabs::default();
        let (a, b) = (t.add('a', true), t.add('b', true));
        let c = t.add('c', false); // next to the active tab, a
        let order = |t: &Tabs<char>| t.iter().map(|x| *x.1).collect::<String>();
        assert_eq!((order(&t).as_str(), t.active_id()), ("acb", a));

        assert_eq!(t.neighbour(-1), Some(b));
        assert!(t.activate(c));
        t.remove(c);
        assert_eq!(t.active_id(), b, "right neighbour takes over");
        t.remove(b);
        assert_eq!(t.active_id(), a, "then the left one");
        let d = t.add('d', true);
        t.reorder(a, 99);
        assert_eq!(order(&t), "da");
        assert!(!t.activate(999));
        t.remove(a);
        t.remove(d);
        assert_eq!((t.active().is_none(), t.neighbour(1)), (true, None));
    }
}
