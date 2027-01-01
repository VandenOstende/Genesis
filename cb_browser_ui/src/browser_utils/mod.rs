use kay::{World};

pub trait FrameListener {
    fn on_frame(&mut self, world: &mut World);
}

/// Pack GPU attributes in shader order. Rust's default struct layout is not a
/// binary contract and modern compilers can reorder fields.
pub fn flatten_vertices(vertices: &[::michelangelo::Vertex]) -> Vec<f32> {
    let mut result = Vec::with_capacity(vertices.len() * 3);
    for vertex in vertices { result.extend_from_slice(&vertex.position); }
    result
}

pub fn flatten_instances(instances: &[::michelangelo::Instance]) -> Vec<f32> {
    let mut result = Vec::with_capacity(instances.len() * 8);
    for instance in instances {
        result.extend_from_slice(&instance.instance_position);
        result.extend_from_slice(&instance.instance_direction);
        result.extend_from_slice(&instance.instance_color);
    }
    result
}

pub fn to_js_mesh(mesh: &::michelangelo::Mesh) -> ::stdweb::Value {
    let vertices: ::stdweb::web::TypedArray<f32> = flatten_vertices(&mesh.vertices).as_slice().into();
    let indices: ::stdweb::web::TypedArray<u16> = (&*mesh.indices).into();

    let value = js! {
        return {
            vertices: @{vertices},
            indices: @{indices}
        };
    };
    value
}

pub fn updated_groups_to_js(group_changes: Vec<::michelangelo::GroupChange>) -> ::stdweb::Array {
    ::stdweb::Array::from(
        group_changes
            .iter()
            .map(|change| {
                ::stdweb::Array::from(vec![
                    ::stdweb::Value::from(change.group_id as u32),
                    to_js_mesh(&change.new_group_mesh),
                ])
            })
            .collect::<Vec<_>>(),
    )
}

mod kay_auto;
pub use self::kay_auto::*;
