//! Waypoint networks: what scripts ask of the graphs (the kind of a waypoint,
//! the closest waypoint, the ways characters walk).
//!
//! A way is the list of waypoints a character follows, built from a graph by
//! a call and walked by index. Which arcs a walker may take is judged by
//! capabilities: an arc that asks for nothing, or for something the walker has
//! (any of its bits), can be taken.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use r3_data::level::graph::Graph;
use r3_data::level::memory::Ptr;

use crate::value::Value;
use crate::world::{ActorId, World};

/// The longest way a random walk builds.
const MAX_WALK: usize = 64;

fn node_of(graph: &Graph, wp: Ptr) -> Option<usize> {
    graph.nodes.iter().position(|n| n.waypoint == Some(wp))
}

fn passable(arc_capabilities: u32, walker: u32) -> bool {
    arc_capabilities == 0 || walker == 0 || arc_capabilities & walker != 0
}

/// The cheapest way between two nodes, as node indices.
fn cheapest(graph: &Graph, from: usize, to: usize, walker: u32) -> Option<Vec<usize>> {
    let mut best: HashMap<usize, i64> = HashMap::new();
    let mut came: HashMap<usize, usize> = HashMap::new();
    let mut open = BinaryHeap::new();
    best.insert(from, 0);
    open.push(Reverse((0i64, from)));
    while let Some(Reverse((cost, n))) = open.pop() {
        if n == to {
            let mut path = vec![n];
            let mut at = n;
            while let Some(&p) = came.get(&at) {
                path.push(p);
                at = p;
            }
            path.reverse();
            return Some(path);
        }
        if best.get(&n).is_some_and(|&b| cost > b) {
            continue;
        }
        for arc in &graph.nodes[n].arcs {
            if !passable(arc.capabilities, walker) {
                continue;
            }
            let c = cost + arc.weight.max(1) as i64;
            if best.get(&arc.to).is_none_or(|&b| c < b) {
                best.insert(arc.to, c);
                came.insert(arc.to, n);
                open.push(Reverse((c, arc.to)));
            }
        }
    }
    None
}

impl World {
    fn graph_of(&self, v: Option<&Value>) -> Option<(Ptr, &Graph)> {
        let p = v?.ptr()?;
        self.graphs.get(&p).map(|g| (p, g))
    }

    /// The waypoint at an index of the character's way.
    fn way_waypoint(&self, a: ActorId, index: i32) -> Value {
        usize::try_from(index).ok().and_then(|i| self.actors[a].way.path.get(i)).map_or(Value::NOBODY, |p| Value::Ptr(Some(*p)))
    }

    /// The arc between two neighbours on a way.
    fn arc_between(graph: &Graph, a: Ptr, b: Ptr) -> Option<&r3_data::level::graph::Arc> {
        let (from, to) = (node_of(graph, a)?, node_of(graph, b)?);
        graph.nodes[from].arcs.iter().find(|arc| arc.to == to)
    }

    /// The closest waypoint of a graph to a character that fits: it has the
    /// kind (all of its bits; 0 asks for none), lies within `half_angle`
    /// degrees of where the character faces (0 asks for none) and is none of
    /// the two to leave out.
    fn closest_waypoint(&self, a: ActorId, graph: &Graph, kind: u32, half_angle: f32, leave_out: [Option<Ptr>; 2]) -> Value {
        let (at, facing) = (self.actors[a].position(), self.actors[a].rotation().x_axis);
        let limit = half_angle.to_radians().cos();
        let mut best: Option<(f32, Ptr)> = None;
        for n in &graph.nodes {
            let Some(wp) = n.waypoint else { continue };
            if leave_out.contains(&Some(wp)) || n.kind & kind != kind {
                continue;
            }
            let Some(w) = self.waypoints.get(&wp) else { continue };
            let to = w.position - at;
            if half_angle > 0.0 && to.normalize_or_zero().dot(facing) < limit {
                continue;
            }
            let d = to.length();
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, wp));
            }
        }
        Value::Ptr(best.map(|(_, p)| p))
    }

    /// The conditions about waypoints. `None` when `name` isn't one of them.
    pub(crate) fn network_condition(&mut self, name: &str, args: &[Value]) -> Option<bool> {
        Some(match name {
            // standing in its zone: close enough, as the waypoint's radius tells
            "CollisionWP" => {
                let who = args.first().and_then(|v| self.actor_of_value(v));
                let wp = args.get(1).and_then(|v| v.ptr()).and_then(|p| self.waypoints.get(&p));
                matches!((who, wp), (Some(a), Some(w)) if (self.actors[a].position() - w.position).length() <= w.radius)
            }
            _ => return None,
        })
    }

    /// The functions about waypoints and graphs. `None` when `name` isn't one
    /// of them.
    pub(crate) fn network_function(&mut self, name: &str, args: &[Value], me: ActorId) -> Option<Value> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        Some(match name {
            "NetworkGetTypeOfWP" => match (self.graph_of(args.first()), arg(1).ptr()) {
                (Some((_, g)), Some(wp)) => node_of(g, wp).map_or(Value::Int(0), |n| Value::Int(g.nodes[n].kind as i32)),
                _ => Value::Int(0),
            },
            // the waypoint of the graph nearest to the character, within a cone
            "ReseauWPLePlusProcheAvecAngle" => match self.graph_of(args.first()) {
                Some((_, g)) => {
                    let leave_out = [arg(3).ptr(), arg(4).ptr()];
                    self.closest_waypoint(me, g, arg(2).int() as u32, arg(1).float(), leave_out)
                }
                None => Value::NOBODY,
            },
            // the one it is heading for: nearest among those ahead, else the nearest
            "ReseauWPLePlusDansLAxe" => match self.graph_of(args.first()) {
                Some((_, g)) => {
                    let ahead = self.closest_waypoint(me, g, 0, 90.0, [None, None]);
                    if ahead.ptr().is_some() {
                        ahead
                    } else {
                        self.closest_waypoint(me, g, 0, 0.0, [None, None])
                    }
                }
                None => Value::NOBODY,
            },
            "NetworkAllocateGraphToMSWay" => match self.graph_of(args.first()) {
                Some((p, _)) => {
                    let way = &mut self.actors[me].way;
                    way.graph = Some(p);
                    way.capabilities = arg(1).int() as u32;
                    way.path.clear();
                    way.path.extend(arg(2).ptr());
                    way.index = 0;
                    Value::Int(1)
                }
                None => Value::Int(0),
            },
            // the cheapest way from one waypoint to another, in the character's graph
            "NetworkBuildOrderedPath" => {
                let walker = arg(2).int() as u32;
                let graph = self.actors[me].way.graph.and_then(|p| self.graphs.get(&p));
                let found = graph.and_then(|g| {
                    let (from, to) = (node_of(g, arg(0).ptr()?)?, node_of(g, arg(1).ptr()?)?);
                    let path = cheapest(g, from, to, walker)?;
                    Some(path.iter().filter_map(|&n| g.nodes[n].waypoint).collect::<Vec<_>>())
                });
                let way = &mut self.actors[me].way;
                match found {
                    Some(path) => {
                        way.capabilities = walker;
                        way.path = path;
                        way.index = 0;
                        Value::Bool(true)
                    }
                    None => Value::Bool(false),
                }
            }
            // a random way along the arcs, round and back to where it started
            "NetworkBuildRandomCircularPath" | "NetworkBuildRandomPath" => {
                let circular = name == "NetworkBuildRandomCircularPath";
                let Some((p, g)) = self.graph_of(args.first()) else { return Some(Value::Bool(false)) };
                let (Some(start), walker) = (arg(1).ptr().and_then(|w| node_of(g, w)), self.actors[me].way.capabilities) else { return Some(Value::Bool(false)) };
                let g = g.clone();
                let mut path = vec![start];
                let mut at = start;
                let mut closed = !circular;
                for _ in 0..MAX_WALK {
                    let options: Vec<usize> = g.nodes[at].arcs.iter().filter(|a| passable(a.capabilities, walker)).map(|a| a.to).collect();
                    if options.is_empty() {
                        break;
                    }
                    // prefer going on to coming straight back
                    let forward: Vec<usize> = options.iter().copied().filter(|n| path.len() < 2 || *n != path[path.len() - 2]).collect();
                    let pool = if forward.is_empty() { &options } else { &forward };
                    at = pool[self.random() as usize % pool.len()];
                    path.push(at);
                    if circular && at == start {
                        closed = true;
                        break;
                    }
                    if !circular && path.len() >= 8 {
                        break;
                    }
                }
                let way = &mut self.actors[me].way;
                if closed && path.len() > 1 {
                    way.graph = Some(p);
                    way.path = path.iter().filter_map(|&n| g.nodes[n].waypoint).collect();
                    way.index = 0;
                }
                Value::Bool(closed && path.len() > 1)
            }
            "NetworkGetIndexOfWPInMSWay" => {
                let index = arg(0).int();
                self.way_waypoint(me, index)
            }
            "ReseauLitWPAIndex" => self.way_waypoint(me, arg(0).int()),
            "ReseauLitIndexCourant" => Value::Int(self.actors[me].way.index),
            "ReseauForceIndexCourant" => {
                let way = &mut self.actors[me].way;
                way.index = arg(0).int().clamp(0, way.path.len().max(1) as i32 - 1);
                Value::Int(way.index)
            }
            "ReseauLitDernierIndex" => Value::Int(self.actors[me].way.path.len() as i32 - 1),
            "ReseauDecrementIndex" => {
                let way = &mut self.actors[me].way;
                way.index = (way.index - 1).max(0);
                Value::Int(way.index)
            }
            "NetworkForceWPToCurrent" => {
                let wp = arg(0).ptr();
                let way = &mut self.actors[me].way;
                if let Some(i) = wp.and_then(|w| way.path.iter().position(|p| *p == w)) {
                    way.index = i as i32;
                }
                Value::Int(way.index)
            }
            "ReseauLitPoidsLiaisonAIndex" | "ReseauLitCapaciteLiaisonAIndex" => {
                let index = if name == "ReseauLitPoidsLiaisonAIndex" { arg(0).int() } else { self.actors[me].way.index };
                let way = &self.actors[me].way;
                let arc = usize::try_from(index).ok().and_then(|i| Some((way.path.get(i)?, way.path.get(i + 1)?))).and_then(|(a, b)| {
                    let g = self.graphs.get(&way.graph?)?;
                    Self::arc_between(g, *a, *b)
                });
                match (arc, name == "ReseauLitPoidsLiaisonAIndex") {
                    (Some(a), true) => Value::Int(a.weight),
                    (Some(a), false) => Value::Int(a.capabilities as i32),
                    _ => Value::Int(0),
                }
            }
            "ReseauLitPoidsLiaisonDansGraph" | "ReseauLitCapaciteLiaisonDansGraph" => {
                let arc = self.graph_of(args.first()).and_then(|(_, g)| Self::arc_between(g, arg(1).ptr()?, arg(2).ptr()?));
                match (arc, name == "ReseauLitPoidsLiaisonDansGraph") {
                    (Some(a), true) => Value::Int(a.weight),
                    (Some(a), false) => Value::Int(a.capabilities as i32),
                    _ => Value::Int(0),
                }
            }
            _ => return None,
        })
    }

    /// The procedures about waypoints and graphs. `false` when `name` isn't
    /// one of them.
    pub(crate) fn network_procedure(&mut self, name: &str, args: &[Value]) -> bool {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Void);
        match name {
            // what a waypoint is: 0 takes the kinds away, 1 sets them, 4 adds them, 5 puts it back as it began
            "ChangeTypeOfWP" => {
                let (Some(graph), Some(wp)) = (arg(0).ptr(), arg(1).ptr()) else { return true };
                let (kinds, mode) = (arg(2).int() as u32, arg(3).int());
                if let Some(g) = self.graphs.get_mut(&graph) {
                    if let Some(n) = node_of(g, wp) {
                        let node = &mut g.nodes[n];
                        node.kind = match mode {
                            0 => node.kind & !kinds,
                            1 => kinds,
                            4 => node.kind | kinds,
                            5 => node.initial_kind,
                            _ => node.kind,
                        };
                    }
                }
            }
            "ReinitGraph" => {
                if let Some(g) = arg(0).ptr().and_then(|p| self.graphs.get_mut(&p)) {
                    for n in &mut g.nodes {
                        n.kind = n.initial_kind;
                    }
                }
            }
            "SetRadiusWP" => {
                if let Some(w) = arg(0).ptr().and_then(|p| self.waypoints.get_mut(&p)) {
                    w.radius = arg(1).float();
                }
            }
            "SetPositionAbsWP" => {
                if let Some(w) = arg(0).ptr().and_then(|p| self.waypoints.get_mut(&p)) {
                    w.position = arg(1).vector();
                }
            }
            _ => return false,
        }
        true
    }
}
