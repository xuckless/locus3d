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
# Shaders that let light through. glTF as the engine reads it has only alpha for them: a thin, smooth and nearly clear film,
# black so that it adds highlights and no haze.
CLEAR = {"BSDF_TRANSPARENT", "BSDF_REFRACTION", "BSDF_GLASS"}
FILM = {"Base Color": (0, 0, 0, 1), "Roughness": 0.05, "Alpha": 0.1}
# Shaders that are a Principled BSDF with fewer inputs: where theirs go, and what the rest is set to.
SIMPLE = {
    "BSDF_DIFFUSE": ({"Color": "Base Color", "Normal": "Normal"}, {"Roughness": 1.0}),
    "BSDF_GLOSSY": ({"Color": "Base Color", "Roughness": "Roughness", "Normal": "Normal"}, {"Metallic": 1.0}),
    "EMISSION": ({"Color": "Emission Color", "Strength": "Emission Strength"}, {"Base Color": (0, 0, 0, 1)}),
}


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
            one_output(material.node_tree)
            if stand_in(material.node_tree):
                yield f"{material.name}: its shaders come over as the nearest Principled BSDF", False
            # As the exporter sees it: without groups, reroutes and what comes to a constant. It lasts as long as its name.
            inline = bpy.types.InlineShaderNodes.from_material(material)
            surface = surface_of(inline.node_tree)
            if surface is None or surface.type in ("EMISSION", "BACKGROUND"):
                continue
            here = surface_of(material.node_tree)
            if surface.type != "BSDF_PRINCIPLED" or here is None or here.type != surface.type:
                yield f"{material.name}: only a material whose Surface is a Principled BSDF, and not a group, comes over", False
                continue
            if here.inputs["Anisotropic"].is_linked or here.inputs["Anisotropic"].default_value:
                for link in here.inputs["Anisotropic"].links:
                    material.node_tree.links.remove(link)
                here.inputs["Anisotropic"].default_value = 0
                yield f"{material.name}: its Anisotropic is left out, as the engine would need tangents along the strands", False
            hard = [socket.name for socket in surface.inputs if not is_plain(socket)]
            is_baked = any(name in CHANNELS for name in hard)
            # What keeps a picture of its own would have it on another map than the baked ones.
            lost = [socket.name for socket in surface.inputs if socket.is_linked] if is_baked else hard
            for name in lost:
                if name not in CHANNELS:
                    yield f"{material.name}: its {name} can't be a picture in glTF, or not beside baked ones", False
            if not is_baked:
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


def one_output(tree):
    """Leaves one output, for every renderer. With one for Cycles and one for EEVEE the exporter may find neither."""
    kept = tree.get_output_node("CYCLES") or tree.get_output_node("EEVEE")
    for node in [node for node in tree.nodes if node.type == "OUTPUT_MATERIAL" and node != kept] if kept else ():
        tree.nodes.remove(node)
    if kept:
        kept.target, kept.is_active_output = "ALL", True


def surface_of(tree):
    """The shader that a material shows, or None."""
    output = tree.get_output_node("CYCLES")
    links = output.inputs["Surface"].links if output else ()
    return links[0].from_node if links else None


def stand_in(tree):
    """Puts a Principled BSDF in the place of shaders that come near to one: a simple one, one that is partly clear, and
    glass. Gives whether it did."""
    top = surface_of(tree)
    if top is None or top.type == "BSDF_PRINCIPLED" or top.type == "EMISSION":
        return False
    nodes, links = tree.nodes, tree.links
    shader, factor, clear_first = top, None, False
    if top.type == "MIX_SHADER":
        factor, *sides = top.inputs
        sides = [side.links[0].from_node if side.is_linked else None for side in sides]
        kinds = [side.type if side else "BSDF_TRANSPARENT" for side in sides]
        if kinds.count("BSDF_TRANSPARENT") == 1:
            clear_first = kinds[0] == "BSDF_TRANSPARENT"
            shader = sides[1 if clear_first else 0]
    if shader.type == "BSDF_PRINCIPLED":
        # One with an alpha of its own keeps that.
        made = shader
        if made.inputs["Alpha"].is_linked:
            factor = None
    elif shader.type in SIMPLE:
        made = nodes.new("ShaderNodeBsdfPrincipled")
        places, values = SIMPLE[shader.type]
        for name, value in values.items():
            made.inputs[name].default_value = value
        for name, place in places.items():
            given = shader.inputs[name]
            if given.is_linked:
                links.new(given.links[0].from_socket, made.inputs[place])
            elif name != "Normal":
                made.inputs[place].default_value = given.default_value
    elif shaders_below(top) & CLEAR:
        made, factor = nodes.new("ShaderNodeBsdfPrincipled"), None
        for name, value in FILM.items():
            made.inputs[name].default_value = value
    else:
        return False
    if factor and factor.is_linked:
        amount = factor.links[0].from_socket
        if not clear_first:
            rest = nodes.new("ShaderNodeMath")
            rest.operation, rest.inputs[0].default_value = "SUBTRACT", 1.0
            links.new(amount, rest.inputs[1])
            amount = rest.outputs[0]
        links.new(amount, made.inputs["Alpha"])
    elif factor:
        amount = factor.default_value
        made.inputs["Alpha"].default_value = amount if clear_first else 1 - amount
    links.new(made.outputs[0], tree.get_output_node("CYCLES").inputs["Surface"])
    return True


def shaders_below(node):
    """The kinds of all shaders that a shader is made of, itself among them."""
    below = [link.from_node for socket in node.inputs if socket.type == "SHADER" for link in socket.links]
    return {node.type}.union(*map(shaders_below, below))


def is_plain(socket):
    """Whether the exporter can say what leads into a socket."""
    if not socket.is_linked:
        return True
    node = socket.links[0].from_node
    # A surface over several pictures becomes one: the exporter wants them as files, and the engine has no tiles.
    if node.type == "TEX_IMAGE" and node.image and node.image.source == "TILED":
        return False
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
    for socket in surface.inputs:
        if socket.is_linked and socket.name not in CHANNELS:
            links.remove(socket.links[0])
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
