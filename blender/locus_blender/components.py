"""The engine's components on an object or a bone, edited by the schemas of the engine's types.

The one truth is the JSON in its custom property "locus" (export.py). The form's fields hold nothing: they read
that JSON and write it. So scripts and agents set the property, and it survives without the add-on or its types.
"""

import json
import struct

import bpy

from . import project as projects
from . import schema
from .export import COMPONENTS, project_of, read_components
from .project import Trouble


# Where the forms are: that of a bone on its armature, which has one active bone, the one that the editor shows.
HOLDERS = (bpy.types.Object, bpy.types.Armature)


class State:
    """What the form was last made of."""

    types = {}
    # Of the kept types: file and time.
    version = None
    # (component, path in it) to the name of the field.
    names = {}
    form = None


def owner_in(context):
    """What the components are of: the bone, where the Properties editor shows one, or the object."""
    return getattr(context, "bone", None) or context.object


def owner_of(form):
    """The object or the bone that a form shows."""
    holder = form.id_data
    return holder.bones.active if isinstance(holder, bpy.types.Armature) else holder


def along(bone):
    """A capsule around a bone, a third as thick as the bone is long. A bone begins at its joint and goes along Y."""
    length = bone.length
    shape = {"Capsule": {"radius": shortest(length / 6), "length": shortest(length * 2 / 3)}}
    return {"At": {"shape": shape, "center": [0, shortest(length / 2), 0]}}


# What a bone gets, where it is not the engine's default.
OF_BONES = {"Solid": along}


def write_components(owner, components):
    if components:
        owner[COMPONENTS] = json.dumps(components)
    else:
        owner.pop(COMPONENTS, None)


def read_or_none(owner):
    try:
        return read_components(owner)
    except ValueError:
        return {}


def value_at(owner, component, path, of):
    """The value there or, where it is left out, the one the engine would take."""
    for whole in (read_or_none(owner).get(component), State.types[component]["default"]):
        try:
            return schema.dig(whole, path)
        except KeyError:
            pass
    return schema.blank(of)


def shortest(number):
    """Blender keeps 32 bits: 0.8 and not 0.800000011920929."""
    bits = struct.pack("f", number)
    texts = (f"{number:.{digits}g}" for digits in range(6, 10))
    return next(float(text) for text in texts if struct.pack("f", float(text)) == bits)


def field(component, path, of, kind):
    """The Blender property for one place in a component."""

    def get():
        return lambda self: load(value_at(owner_of(self), component, path, of))

    def set_():
        def change(self, new):
            owner = owner_of(self)
            components = read_or_none(owner)
            try:
                components[component] = schema.put(components.get(component), path, store(new))
            except ValueError:
                return  # Half-typed JSON.
            write_components(owner, components)

        return change

    label = path[-1] if path else component
    match kind:
        case "choice":
            choices = schema.variants(of)
            names = list(choices)

            def load(value):
                name = next(iter(value)) if isinstance(value, dict) else value
                return names.index(name) if name in names else 0

            def store(index):
                held = choices[names[index]]
                return names[index] if held is None else {names[index]: schema.blank(held)}

            items = [(name, name, "") for name in names]
            return bpy.props.EnumProperty(name=label, items=items, get=get(), set=set_())
        case "optional":
            load, store = lambda value: value is not None, lambda on: schema.blank(of["anyOf"][1]) if on else None
            return bpy.props.BoolProperty(name=label, get=get(), set=set_())
        case "vector":
            size = len(of["prefixItems"])
            load, store = list, lambda numbers: [shortest(number) for number in numbers]
            return bpy.props.FloatVectorProperty(name=label, size=size, get=get(), set=set_())
        case "json":
            load, store = json.dumps, json.loads
            return bpy.props.StringProperty(name=label, description="JSON", get=get(), set=set_())
        case "number":
            load, store = float, shortest
            return bpy.props.FloatProperty(name=label, get=get(), set=set_())
        case "integer":
            load, store = lambda value: max(-(2**31), min(2**31 - 1, int(value))), int
            return bpy.props.IntProperty(name=label, get=get(), set=set_())
        case "boolean":
            load, store = bool, bool
            return bpy.props.BoolProperty(name=label, get=get(), set=set_())
        case "string":
            load, store = str, str
            return bpy.props.StringProperty(name=label, get=get(), set=set_())


def places(of, path=()):
    """Every place of a component that has a field, with those of all choices."""
    kind = schema.form(of)
    if kind != "struct":
        yield path, of, kind
    below = {
        "struct": lambda: of["properties"],
        "choice": lambda: {name: held for name, held in schema.variants(of).items() if held},
    }.get(kind, dict)()
    for name, held in below.items():
        yield from places(held, (*path, name))
    if kind == "optional":
        yield from places(of["anyOf"][1], path)


def refresh(scene):
    """Makes the form anew when the kept types changed. Not while drawing, where Blender forbids it."""
    try:
        path = project_of(scene) / projects.TYPES
        version = (path, path.stat().st_mtime_ns)
    except (Trouble, OSError):
        version = None
    if version == State.version:
        return
    drop_form()
    State.version = version
    State.types = projects.read_types(path.parent.parent) if version else {}
    annotations = {}
    for component, kind in State.types.items():
        for place, of, shape in places(kind["schema"]):
            name = f"f{len(annotations)}"
            annotations[name] = field(component, place, of, shape)
            State.names[component, place, shape] = name
    State.form = type("LocusForm", (bpy.types.PropertyGroup,), {"__annotations__": annotations})
    bpy.utils.register_class(State.form)
    for holder in HOLDERS:
        holder.locus_form = bpy.props.PointerProperty(type=State.form)


def drop_form():
    if State.form:
        for holder in HOLDERS:
            del holder.locus_form
        bpy.utils.unregister_class(State.form)
    State.form, State.version, State.types, State.names = None, None, {}, {}


def draw_value(layout, owner, component, of, path=()):
    kind = schema.form(of)
    if kind == "struct":
        for name, held in of["properties"].items():
            draw_value(layout, owner, component, held, (*path, name))
        return
    layout.prop(owner.id_data.locus_form, State.names[component, path, kind])
    if kind == "choice":
        value = value_at(owner, component, path, of)
        name = next(iter(value)) if isinstance(value, dict) else value
        if held := schema.variants(of).get(name):
            draw_value(layout.column(), owner, component, held, (*path, name))
    elif kind == "optional" and value_at(owner, component, path, of) is not None:
        draw_value(layout.column(), owner, component, of["anyOf"][1], path)


class AddComponent(bpy.types.Operator):
    """Put one of the engine's components on the object or the bone"""

    bl_idname = "locus.add_component"
    bl_label = "Add Component"
    bl_options = {"REGISTER", "UNDO"}

    name: bpy.props.StringProperty()

    @classmethod
    def poll(cls, context):
        return owner_in(context) is not None

    def execute(self, context):
        owner = owner_in(context)
        if self.name not in State.types:
            self.report({"ERROR"}, f"the engine has no component {self.name!r}")
            return {"CANCELLED"}
        try:
            components = read_components(owner)
        except ValueError as error:
            self.report({"ERROR"}, f"the property {COMPONENTS!r} is not JSON: {error}")
            return {"CANCELLED"}
        fitting = OF_BONES.get(self.name) if isinstance(owner, bpy.types.Bone) else None
        components.setdefault(self.name, fitting(owner) if fitting else State.types[self.name]["default"])
        write_components(owner, components)
        return {"FINISHED"}


class RemoveComponent(bpy.types.Operator):
    """Take the component off the object or the bone"""

    bl_idname = "locus.remove_component"
    bl_label = "Remove Component"
    bl_options = {"REGISTER", "UNDO"}

    name: bpy.props.StringProperty()

    def execute(self, context):
        owner = owner_in(context)
        components = read_components(owner)
        components.pop(self.name, None)
        write_components(owner, components)
        return {"FINISHED"}


class FetchTypes(bpy.types.Operator):
    """Ask the engine that runs in the project which components there are"""

    bl_idname = "locus.fetch_types"
    bl_label = "Read from the Engine"

    def execute(self, context):
        try:
            if not projects.fetch_types(project_of(context.scene)):
                raise Trouble("no engine runs in this project: open it in the editor, or `locus start` there")
        except (Trouble, OSError, ValueError) as error:
            self.report({"ERROR"}, str(error))
            return {"CANCELLED"}
        refresh(context.scene)
        return {"FINISHED"}


class AddMenu(bpy.types.Menu):
    bl_idname = "LOCUS_MT_add_component"
    bl_label = "Add Component"

    def draw(self, context):
        there = read_or_none(owner_in(context))
        for name in State.types:
            if name not in there and name not in schema.OF_THE_NODE:
                self.layout.operator(AddComponent.bl_idname, text=name).name = name


class ComponentsPanel:
    bl_label = "locus3d Components"
    bl_space_type = "PROPERTIES"
    bl_region_type = "WINDOW"

    def draw(self, context):
        layout, owner = self.layout, owner_in(context)
        layout.use_property_split = True
        try:
            components = read_components(owner)
        except ValueError as error:
            layout.label(text=f"The property {COMPONENTS!r} is not JSON: {error}", icon="ERROR")
            return
        for name, value in components.items():
            box = layout.box()
            row = box.row()
            row.label(text=name)
            row.operator(RemoveComponent.bl_idname, text="", icon="X").name = name
            if name in State.types:
                draw_value(box, owner, name, State.types[name]["schema"])
            else:
                box.label(text=json.dumps(value))
        if State.types:
            for trouble in schema.troubles(State.types, components):
                layout.label(text=trouble, icon="ERROR")
            layout.menu(AddMenu.bl_idname, icon="ADD")
            layout.label(text="Sizes are the engine's: Y is up")
        else:
            layout.label(text="The engine's components are not known yet")
        layout.operator(FetchTypes.bl_idname, icon="FILE_REFRESH")


class ObjectPanel(ComponentsPanel, bpy.types.Panel):
    bl_idname = "LOCUS_PT_components"
    bl_context = "object"


class BonePanel(ComponentsPanel, bpy.types.Panel):
    """Not while the armature is edited, when its bones are others, nor for one that is pinned."""

    bl_idname = "LOCUS_PT_bone_components"
    bl_context = "bone"

    @classmethod
    def poll(cls, context):
        return context.bone and context.bone == context.bone.id_data.bones.active


classes = (AddComponent, RemoveComponent, FetchTypes, AddMenu, ObjectPanel, BonePanel)


def register():
    for of in classes:
        bpy.utils.register_class(of)


def unregister():
    drop_form()
    for of in reversed(classes):
        bpy.utils.unregister_class(of)
