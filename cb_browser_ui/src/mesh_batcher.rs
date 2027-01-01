//! Render-only mesh batching. A native prototype can generate many triangles
//! (particularly tight curves and loop intersections). Keep the existing
//! renderer's small u16-indexed groups while accepting arbitrarily many
//! source pieces per logical key. Replacing/removing a key retires every chunk.
use michelangelo::{Mesh, Vertex, GroupChange};
use michelangelo::MeshGrouper as FixedMeshGrouper;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

pub struct MeshGrouper<K: Hash + Eq + Clone> {
    inner: FixedMeshGrouper<(K, usize)>,
    counts: HashMap<K,usize>,
    max_vertices: usize,
}

impl<K: Hash + Eq + Clone> MeshGrouper<K> {
    pub fn new(max_vertices: usize) -> Self {
        assert!(max_vertices >= 3 && max_vertices <= u16::MAX as usize);
        Self { inner: FixedMeshGrouper::new(max_vertices), counts: HashMap::new(), max_vertices }
    }

    pub fn update<RemI: IntoIterator<Item=K>, AddI: IntoIterator<Item=(K,Mesh)>>(
        &mut self, to_remove: RemI, to_add: AddI
    ) -> Vec<GroupChange> {
        let mut pieces: Vec<(K, Vec<Mesh>)> = Vec::new();
        let mut by_key: HashMap<K,usize> = HashMap::new();
        // Multiple source meshes under the same prototype are intentional:
        // do not concatenate them into one u16-indexed mesh.
        for (key, mesh) in to_add {
            let at = match by_key.get(&key) {
                Some(&at) => at,
                None => { let at=pieces.len(); by_key.insert(key.clone(),at); pieces.push((key,Vec::new())); at }
            };
            pieces[at].1.extend(split_mesh(mesh,self.max_vertices));
        }
        let mut removed=HashSet::new();
        let mut old_chunks=Vec::new();
        for key in to_remove.into_iter().chain(pieces.iter().map(|(key,_)|key.clone())) {
            if removed.insert(key.clone()) {
                if let Some(count)=self.counts.remove(&key) {
                    old_chunks.extend((0..count).map(|part|(key.clone(),part)));
                }
            }
        }
        let mut new_chunks=Vec::new();
        for (key,chunks) in pieces {
            if !chunks.is_empty() {
                self.counts.insert(key.clone(),chunks.len());
                new_chunks.extend(chunks.into_iter().enumerate().map(|(part,mesh)|((key.clone(),part),mesh)));
            }
        }
        self.inner.update(old_chunks,new_chunks)
    }
}

/// Preserve triangle order, winding, and coordinates. A vertex shared across
/// chunk boundaries is copied, never dropped. An invalid source index is
/// ignored with a diagnostic rather than crashing the entire browser.
fn split_mesh(mesh: Mesh, max_vertices:usize) -> Vec<Mesh> {
    if mesh.indices.is_empty() { return Vec::new(); }
    if mesh.vertices.len()<=max_vertices && mesh.indices.len()%3==0
        && mesh.indices.iter().all(|i|(*i as usize)<mesh.vertices.len()) {
        return vec![mesh];
    }
    let mut chunks=Vec::new();
    let mut vertices:Vec<Vertex>=Vec::new();
    let mut indices:Vec<u16>=Vec::new();
    let mut mapping:HashMap<u16,u16>=HashMap::new();
    let flush=|chunks:&mut Vec<Mesh>,vertices:&mut Vec<Vertex>,indices:&mut Vec<u16>,mapping:&mut HashMap<u16,u16>| {
        if !indices.is_empty() { chunks.push(Mesh::new(std::mem::take(vertices),std::mem::take(indices))); }
        mapping.clear();
    };
    let mut invalid=mesh.indices.len()%3!=0;
    for triangle in mesh.indices.chunks_exact(3) {
        if triangle.iter().any(|i|*i as usize>=mesh.vertices.len()) {
            invalid=true;
            continue;
        }
        let needed=triangle.iter().filter(|i|!mapping.contains_key(*i)).count();
        if vertices.len()+needed>max_vertices {
            flush(&mut chunks,&mut vertices,&mut indices,&mut mapping);
        }
        for &idx in triangle {
            let local=*mapping.entry(idx).or_insert_with(||{
                let local=vertices.len() as u16;
                vertices.push(mesh.vertices[idx as usize]);
                local
            });
            indices.push(local);
        }
    }
    flush(&mut chunks,&mut vertices,&mut indices,&mut mapping);
    if invalid { eprintln!("Discarded invalid render-only mesh triangle(s)"); }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fan(n:usize) -> Mesh {
        Mesh::new((0..n).map(|i|Vertex{position:[i as f32, (i%7) as f32,0.]}).collect(),
            (1..n-1).flat_map(|i|vec![0,i as u16,(i+1) as u16]).collect())
    }
    fn triangles(m:&Mesh)->Vec<[f32;3]> {
        m.indices.iter().map(|i|m.vertices[*i as usize].position).collect()
    }
    fn updates(groups:&mut HashMap<usize,Mesh>,changes:Vec<GroupChange>) {
        for c in changes { assert!(c.new_group_mesh.vertices.len()<=2000); groups.insert(c.group_id,c.new_group_mesh); }
    }
    fn total(groups:&HashMap<usize,Mesh>)->usize{groups.values().map(|m|m.indices.len()).sum()}
    #[test]
    fn large_curved_mesh_preserves_all_triangle_coordinates() {
        let source=fan(14001);
        let expected=triangles(&source);
        let chunks=split_mesh(source,2000);
        assert!(chunks.len()>7);
        assert!(chunks.iter().all(|m|m.vertices.len()<=2000 && m.indices.iter().all(|i|(*i as usize)<m.vertices.len())));
        assert_eq!(chunks.iter().flat_map(triangles).collect::<Vec<_>>(),expected);
    }
    #[test]
    fn repeated_prototype_pieces_replace_and_remove_every_chunk() {
        let mut g=MeshGrouper::new(2000);let mut groups=HashMap::new();
        updates(&mut groups,g.update(None,vec![(1,fan(6500)),(1,fan(4000)),(2,fan(500))]));
        assert_eq!(total(&groups),(6498+3998+498)*3);
        updates(&mut groups,g.update(Some(1),vec![(1,fan(5000)),(1,fan(6000))]));
        assert_eq!(total(&groups),(4998+5998+498)*3);
        updates(&mut groups,g.update(None,Some((1,fan(16)))));
        assert_eq!(total(&groups),(14+498)*3);
        updates(&mut groups,g.update(vec![1,1,999],None));
        assert_eq!(total(&groups),498*3);
        updates(&mut groups,g.update(Some(2),None));assert_eq!(total(&groups),0);
    }
    #[test]
    fn malformed_triangle_never_panics_and_valid_geometry_survives() {
        let m=Mesh::new(vec![Vertex{position:[0.,0.,0.]};4],vec![0,1,3,1,2,7,0]);
        let result=split_mesh(m,3); assert_eq!(result.len(),1);assert_eq!(result[0].indices.len(),3);
    }
}
