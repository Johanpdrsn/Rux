use std::collections::HashMap;
use std::fmt;

use crate::chunk::Chunk;
use crate::value::Value;

const INITIAL_GC_THRESHOLD: usize = 1024 * 1024;
const GC_HEAP_GROW_FACTOR: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjId(pub usize);

pub type NativeFn = fn(args: &[Value]) -> Result<Value, String>;

#[derive(Debug, Clone)]
pub struct ObjFunction {
    pub arity: usize,
    pub upvalue_count: usize,
    pub chunk: Chunk,
    pub name: Option<ObjId>,
}

impl ObjFunction {
    pub fn new(name: Option<ObjId>) -> Self {
        Self {
            arity: 0,
            upvalue_count: 0,
            chunk: Chunk::new(),
            name,
        }
    }
}

#[derive(Clone)]
pub struct ObjNative {
    pub arity: usize,
    pub function: NativeFn,
}

impl fmt::Debug for ObjNative {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObjNative")
            .field("arity", &self.arity)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ObjClosure {
    pub function: ObjId,
    pub upvalues: Vec<ObjId>,
}

#[derive(Debug, Clone, Copy)]
pub enum UpvalueLocation {
    Open(usize),
    Closed(Value),
}

#[derive(Debug, Clone)]
pub struct ObjUpvalue {
    pub location: UpvalueLocation,
}

#[derive(Debug, Clone)]
pub struct ObjClass {
    pub name: ObjId,
    pub methods: HashMap<ObjId, ObjId>,
}

#[derive(Debug, Clone)]
pub struct ObjInstance {
    pub class: ObjId,
    pub fields: HashMap<ObjId, Value>,
}

#[derive(Debug, Clone)]
pub struct ObjBoundMethod {
    pub receiver: Value,
    pub method: ObjId,
}

#[derive(Debug, Clone)]
pub enum Obj {
    String(String),
    Function(ObjFunction),
    Native(ObjNative),
    Closure(ObjClosure),
    Upvalue(ObjUpvalue),
    Class(ObjClass),
    Instance(ObjInstance),
    BoundMethod(ObjBoundMethod),
}

impl Obj {
    fn estimated_size(&self) -> usize {
        let base = std::mem::size_of::<Obj>();
        match self {
            Obj::String(s) => base + s.capacity(),
            Obj::Function(f) => {
                base + f.chunk.code.capacity() * std::mem::size_of::<crate::chunk::OpCode>()
                    + f.chunk.constants.capacity() * std::mem::size_of::<Value>()
            }
            Obj::Closure(c) => base + c.upvalues.capacity() * std::mem::size_of::<ObjId>(),
            Obj::Class(c) => base + c.methods.capacity() * std::mem::size_of::<(ObjId, ObjId)>(),
            Obj::Instance(i) => base + i.fields.capacity() * std::mem::size_of::<(ObjId, Value)>(),
            Obj::Native(_) | Obj::Upvalue(_) | Obj::BoundMethod(_) => base,
        }
    }
}

#[derive(Debug)]
struct HeapEntry {
    obj: Obj,
    is_marked: bool,
    size: usize,
}

#[derive(Debug)]
pub struct Heap {
    objects: Vec<Option<HeapEntry>>,
    free_slots: Vec<usize>,
    strings: HashMap<String, ObjId>,
    gray_stack: Vec<ObjId>,
    pub bytes_allocated: usize,
    pub next_gc: usize,
    pub stress_gc: bool,
    pub gc_collections: usize,
}

impl Heap {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            free_slots: Vec::new(),
            strings: HashMap::new(),
            gray_stack: Vec::new(),
            bytes_allocated: 0,
            next_gc: INITIAL_GC_THRESHOLD,
            stress_gc: cfg!(feature = "debug_stress_gc"),
            gc_collections: 0,
        }
    }

    pub fn should_gc(&self) -> bool {
        self.stress_gc || self.bytes_allocated >= self.next_gc
    }

    pub fn alloc(&mut self, obj: Obj) -> ObjId {
        let size = obj.estimated_size();
        self.bytes_allocated += size;

        let entry = HeapEntry {
            obj,
            is_marked: false,
            size,
        };

        let id = if let Some(slot) = self.free_slots.pop() {
            self.objects[slot] = Some(entry);
            ObjId(slot)
        } else {
            let slot = self.objects.len();
            self.objects.push(Some(entry));
            ObjId(slot)
        };

        #[cfg(feature = "debug_log_gc")]
        eprintln!("[gc] alloc {:?} ({} bytes)", id, size);

        id
    }

    pub fn intern_string(&mut self, s: &str) -> ObjId {
        if let Some(&id) = self.strings.get(s) {
            return id;
        }
        let owned = s.to_string();
        let id = self.alloc(Obj::String(owned.clone()));
        self.strings.insert(owned, id);
        id
    }

    pub fn intern_owned_string(&mut self, s: String) -> ObjId {
        if let Some(&id) = self.strings.get(&s) {
            return id;
        }
        let id = self.alloc(Obj::String(s.clone()));
        self.strings.insert(s, id);
        id
    }

    pub fn get(&self, id: ObjId) -> &Obj {
        &self.objects[id.0]
            .as_ref()
            .expect("Dangling ObjId on heap")
            .obj
    }

    pub fn get_mut(&mut self, id: ObjId) -> &mut Obj {
        &mut self.objects[id.0]
            .as_mut()
            .expect("Dangling ObjId on heap")
            .obj
    }

    pub fn is_string(&self, id: ObjId) -> bool {
        matches!(self.get(id), Obj::String(_))
    }

    pub fn as_string(&self, id: ObjId) -> &str {
        match self.get(id) {
            Obj::String(s) => s.as_str(),
            other => panic!("Expected Obj::String, got {:?}", other),
        }
    }

    pub fn as_function(&self, id: ObjId) -> &ObjFunction {
        match self.get(id) {
            Obj::Function(f) => f,
            other => panic!("Expected Obj::Function, got {:?}", other),
        }
    }

    pub fn as_closure(&self, id: ObjId) -> &ObjClosure {
        match self.get(id) {
            Obj::Closure(c) => c,
            other => panic!("Expected Obj::Closure, got {:?}", other),
        }
    }

    pub fn as_upvalue(&self, id: ObjId) -> &ObjUpvalue {
        match self.get(id) {
            Obj::Upvalue(u) => u,
            other => panic!("Expected Obj::Upvalue, got {:?}", other),
        }
    }

    pub fn as_upvalue_mut(&mut self, id: ObjId) -> &mut ObjUpvalue {
        match self.get_mut(id) {
            Obj::Upvalue(u) => u,
            other => panic!("Expected Obj::Upvalue, got {:?}", other),
        }
    }

    pub fn as_class(&self, id: ObjId) -> &ObjClass {
        match self.get(id) {
            Obj::Class(c) => c,
            other => panic!("Expected Obj::Class, got {:?}", other),
        }
    }

    pub fn as_class_mut(&mut self, id: ObjId) -> &mut ObjClass {
        match self.get_mut(id) {
            Obj::Class(c) => c,
            other => panic!("Expected Obj::Class, got {:?}", other),
        }
    }

    pub fn as_instance(&self, id: ObjId) -> &ObjInstance {
        match self.get(id) {
            Obj::Instance(i) => i,
            other => panic!("Expected Obj::Instance, got {:?}", other),
        }
    }

    pub fn as_instance_mut(&mut self, id: ObjId) -> &mut ObjInstance {
        match self.get_mut(id) {
            Obj::Instance(i) => i,
            other => panic!("Expected Obj::Instance, got {:?}", other),
        }
    }

    pub fn format_object(&self, id: ObjId) -> String {
        match self.get(id) {
            Obj::String(s) => s.clone(),
            Obj::Function(f) => match f.name {
                Some(name_id) => format!("<fn {}>", self.as_string(name_id)),
                None => "<script>".to_string(),
            },
            Obj::Native(_) => "<native fn>".to_string(),
            Obj::Closure(c) => self.format_object(c.function),
            Obj::Upvalue(_) => "upvalue".to_string(),
            Obj::Class(c) => self.as_string(c.name).to_string(),
            Obj::Instance(i) => {
                let class_name = self.as_string(self.as_class(i.class).name);
                format!("{} instance", class_name)
            }
            Obj::BoundMethod(b) => self.format_object(b.method),
        }
    }

    pub fn mark_value(&mut self, value: Value) {
        if let Value::Obj(id) = value {
            self.mark_object(id);
        }
    }

    pub fn mark_object(&mut self, id: ObjId) {
        let Some(entry) = self.objects[id.0].as_mut() else {
            return;
        };
        if entry.is_marked {
            return;
        }
        entry.is_marked = true;
        self.gray_stack.push(id);

        #[cfg(feature = "debug_log_gc")]
        eprintln!("[gc] mark {:?}", id);
    }

    pub fn trace_references(&mut self) {
        while let Some(id) = self.gray_stack.pop() {
            self.blacken_object(id);
        }
    }

    fn blacken_object(&mut self, id: ObjId) {
        #[cfg(feature = "debug_log_gc")]
        eprintln!("[gc] blacken {:?}", id);

        let Some(entry) = self.objects[id.0].as_ref() else {
            return;
        };

        // Collect child ObjIds / Values first so we can mutate self.objects for marking.
        let mut obj_refs: Vec<ObjId> = Vec::new();
        let mut val_refs: Vec<Value> = Vec::new();

        match &entry.obj {
            Obj::String(_) | Obj::Native(_) => {}
            Obj::Upvalue(u) => {
                if let UpvalueLocation::Closed(val) = u.location {
                    val_refs.push(val);
                }
            }
            Obj::Function(f) => {
                if let Some(name) = f.name {
                    obj_refs.push(name);
                }
                val_refs.extend_from_slice(&f.chunk.constants);
            }
            Obj::Closure(c) => {
                obj_refs.push(c.function);
                obj_refs.extend_from_slice(&c.upvalues);
            }
            Obj::Class(c) => {
                obj_refs.push(c.name);
                for (&method_name, &method_closure) in &c.methods {
                    obj_refs.push(method_name);
                    obj_refs.push(method_closure);
                }
            }
            Obj::Instance(i) => {
                obj_refs.push(i.class);
                for (&field_name, &field_val) in &i.fields {
                    obj_refs.push(field_name);
                    val_refs.push(field_val);
                }
            }
            Obj::BoundMethod(b) => {
                val_refs.push(b.receiver);
                obj_refs.push(b.method);
            }
        }

        for child in obj_refs {
            self.mark_object(child);
        }
        for val in val_refs {
            self.mark_value(val);
        }
    }

    pub fn remove_white_strings(&mut self) {
        let objects = &self.objects;
        self.strings.retain(|_, &mut id| {
            objects
                .get(id.0)
                .and_then(|slot| slot.as_ref())
                .map(|entry| entry.is_marked)
                .unwrap_or(false)
        });
    }

    pub fn sweep(&mut self) {
        #[cfg(feature = "debug_log_gc")]
        let before = self.bytes_allocated;

        for (idx, slot) in self.objects.iter_mut().enumerate() {
            if let Some(entry) = slot {
                if entry.is_marked {
                    entry.is_marked = false;
                } else {
                    self.bytes_allocated = self.bytes_allocated.saturating_sub(entry.size);
                    *slot = None;
                    self.free_slots.push(idx);
                    #[cfg(feature = "debug_log_gc")]
                    eprintln!("[gc] free ObjId({})", idx);
                }
            }
        }

        self.gc_collections += 1;
        self.next_gc = (self.bytes_allocated * GC_HEAP_GROW_FACTOR).max(INITIAL_GC_THRESHOLD);

        #[cfg(feature = "debug_log_gc")]
        eprintln!(
            "[gc] collected {} bytes (from {} to {}), next at {}",
            before.saturating_sub(self.bytes_allocated),
            before,
            self.bytes_allocated,
            self.next_gc
        );
    }

    pub fn live_object_count(&self) -> usize {
        self.objects.iter().filter(|slot| slot.is_some()).count()
    }
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}
