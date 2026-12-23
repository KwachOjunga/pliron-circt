//! The graph of which module has instances of which.

/// Find a cycle in the instance graph, returned as the modules on it with the
/// first repeated at the end. Iterative depth-first search, so deep
/// hierarchies cannot overflow the stack.
pub(crate) fn find_instance_cycle(callees: &[Vec<usize>]) -> Option<Vec<usize>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        OnPath,
        Done,
    }
    let mut mark = vec![Mark::New; callees.len()];
    for root in 0..callees.len() {
        if mark.get(root) != Some(&Mark::New) {
            continue;
        }
        // Stack of (module, index of the next callee to visit).
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        if let Some(m) = mark.get_mut(root) {
            *m = Mark::OnPath;
        }
        while let Some(&mut (node, ref mut next)) = stack.last_mut() {
            let Some(&callee) = callees.get(node).and_then(|c| c.get(*next)) else {
                if let Some(m) = mark.get_mut(node) {
                    *m = Mark::Done;
                }
                stack.pop();
                continue;
            };
            *next = next.saturating_add(1);
            match mark.get(callee) {
                Some(Mark::OnPath) => {
                    let start = stack.iter().position(|&(n, _)| n == callee).unwrap_or(0);
                    let mut cycle: Vec<usize> = stack
                        .get(start..)
                        .unwrap_or(&[])
                        .iter()
                        .map(|&(n, _)| n)
                        .collect();
                    cycle.push(callee);
                    return Some(cycle);
                }
                Some(Mark::New) => {
                    if let Some(m) = mark.get_mut(callee) {
                        *m = Mark::OnPath;
                    }
                    stack.push((callee, 0));
                }
                _ => {}
            }
        }
    }
    None
}
