"""Bakes to pictures what glTF has no words for: materials with noises, ramps, bumps and mixes. The rest is left alone, as a
picture is always a loss. It changes the scene, so only export.py may use it, on its copy."""

import bpy

# The inputs of a Principled BSDF that can be a picture in glTF, and whether that holds colours or plain numbers.
CHANNELS = {
    "Base Color": "sRGB",
    "Metallic": "Non-Color",
    "Roughness": "Non-Color",
    "Alpha": "Non-Color",
    "Normal": "Non-Color",
    "Emission Color": "sRGB",
}
# What Blender's exporter can say of a channel by itself.
KNOWN = {"TEX_IMAGE", "UVMAP", "MAPPING", "NORMAL_MAP", "SEPARATE_COLOR", "VERTEX_COLOR", "RGB", "VALUE", "REROUTE"}
UVS = "Baked"
SAMPLES = 4


def bake(meshes, size):
    """Bakes the materials of mesh objects that need it. Yields a line for each, and whether it is of one that was baked."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = SAMPLES
    scene.cycles.use_denoising = False
    done = set()
    for owner in meshes:
        if owner.data in done or not owner.data.polygons:
            continue
        done.add(owner.data)
        # By number: a copy takes the place of a material that others have too.
        for index, material in enumerate(list(owner.data.materials)):
            if not material or not material.node_tree:
                continue
            # As the exporter sees it: without groups, reroutes and what comes to a constant. It lasts as long as its name.
            inline = bpy.types.InlineShaderNodes.from_material(material)
            surface = surface_of(inline.node_tree)
            if surface is None or surface.type in ("EMISSION", "BACKGROUND"):
                continue
            here = surface_of(material.node_tree)
            if surface.type != "BSDF_PRINCIPLED" or here is None or here.type != surface.type:
                yield f"{material.name}: only a material whose Surface is a Principled BSDF, and not a group, comes over", False
                continue
            hard = [socket.name for socket in surface.inputs if not is_plain(socket)]
            for name in hard:
                if name not in CHANNELS:
                    yield f"{material.name}: glTF has no picture for its {name}", False
            if not any(name in CHANNELS for name in hard):
                continue
            # All in one map of the surface: the engine has one set of tangents for a mesh.
            channels = [name for name in CHANNELS if surface.inputs[name].is_linked and here.inputs[name].is_linked]
            if material.users > 1:
                material = owner.data.materials[index] = material.copy()
            try:
                bake_one(owner, index, material, channels, size)
            except RuntimeError as error:
                yield f"{material.name} on {owner.name} can't be baked: {str(error).strip()}", False
                continue
            yield f"{material.name} on {owner.name}: {', '.join(channels)}", True


def surface_of(tree):
    """The shader that a material shows, or None."""
    output = tree.get_output_node("CYCLES")
    links = output.inputs["Surface"].links if output else ()
    return links[0].from_node if links else None


def is_plain(socket):
    """Whether the exporter can say what leads into a socket."""
    if not socket.is_linked:
        return True
    node = socket.links[0].from_node
    linked = [other for other in node.inputs if other.is_linked]
    # It can multiply a picture by a number or a colour.
    multiplies = {
        "MIX": lambda: node.blend_type == "MULTIPLY" and node.data_type == "RGBA" and not node.inputs[0].is_linked,
        "MATH": lambda: node.operation == "MULTIPLY",
    }.get(node.type)
    if multiplies and not (multiplies() and len(linked) <= 1):
        return False
    return (multiplies or node.type in KNOWN) and all(map(is_plain, linked))


def bake_one(owner, index, material, channels, size):
    rigs = [modifier.object for modifier in owner.modifiers if modifier.type == "ARMATURE" and modifier.object]
    stood = [rig.data.pose_position for rig in rigs]
    for rig in rigs:
        rig.data.pose_position = "REST"
    unwrap(owner)
    tree = material.node_tree
    nodes, links = tree.nodes, tree.links
    surface = surface_of(tree)
    output = tree.get_output_node("CYCLES").inputs["Surface"]
    light, uvs = nodes.new("ShaderNodeEmission"), nodes.new("ShaderNodeUVMap")
    uvs.uv_map = UVS
    pictures = {}
    # Every material of the mesh has to have a picture to bake to, so the others make room.
    materials = list(owner.data.materials)
    aside, nothing = bpy.data.materials.new("Aside"), bpy.data.images.new("Aside", 1, 1)
    aside.node_tree.nodes.active = aside.node_tree.nodes.new("ShaderNodeTexImage")
    aside.node_tree.nodes.active.image = nothing
    for other in range(len(materials)):
        if other != index:
            owner.data.materials[other] = aside
    try:
        for name in channels:
            picture = nodes.new("ShaderNodeTexImage")
            picture.image = bpy.data.images.new(f"{material.name} {name}", size, size)
            picture.image.colorspace_settings.name = CHANNELS[name]
            nodes.active = picture
            if name == "Normal":
                links.new(surface.outputs[0], output)
            else:
                links.new(surface.inputs[name].links[0].from_socket, light.inputs["Color"])
                links.new(light.outputs[0], output)
            with bpy.context.temp_override(active_object=owner, object=owner, selected_objects=[owner]):
                kind = "NORMAL" if name == "Normal" else "EMIT"
                bpy.ops.object.bake(type=kind, uv_layer=UVS, margin=max(2, size // 64), use_clear=True)
            pictures[name] = picture
    finally:
        links.new(surface.outputs[0], output)
        for number, other in enumerate(materials):
            owner.data.materials[number] = other
        bpy.data.materials.remove(aside)
        bpy.data.images.remove(nothing)
        for rig, pose in zip(rigs, stood):
            rig.data.pose_position = pose
    for name, picture in pictures.items():
        # With no UV map of its own the exporter takes the first.
        links.new(uvs.outputs[0], picture.inputs["Vector"])
        out = picture.outputs["Color"]
        if name == "Normal":
            bend = nodes.new("ShaderNodeNormalMap")
            bend.uv_map = UVS
            links.new(out, bend.inputs["Color"])
            out = bend.outputs[0]
        links.new(out, surface.inputs[name])


def unwrap(owner):
    """A map in which no two faces lie on each other, beside those there are."""
    layers = owner.data.uv_layers
    if UVS in layers:
        return
    # Layers move in memory when one is added.
    shown = layers.active and layers.active.name
    layers.new(name=UVS)
    layers.active = layers[UVS]
    bpy.context.view_layer.objects.active = owner
    bpy.ops.object.select_all(action="DESELECT")
    owner.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.reveal()
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(island_margin=0.01)
    bpy.ops.object.mode_set(mode="OBJECT")
    if shown:
        layers.active = layers[shown]
