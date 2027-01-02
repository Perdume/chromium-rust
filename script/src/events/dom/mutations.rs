// Blink core/dom/mutation_observer{,_registration,_interest_group}.cc,
// mutation_record.cc and child_list_mutation_scope.cc. See upstream/NOTICES.
use super::*;
use boa_engine::{JsSymbol, job::PromiseJob, object::builtins::JsArray};
use boa_gc::{Gc, WeakGc};
use std::collections::BTreeMap;

#[derive(Default)]
struct Queue {
    serial: u64,
    active: BTreeMap<u64, JsObject>,
    slots: Vec<JsObject>,
}
fn queue(cx: &mut Context) -> &mut Queue {
    cx.host_defined_mut().get_mut::<Queue>().unwrap()
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.insert_data(Queue::default());
    cx.register_global_class::<Observer>()?;
    cx.register_global_class::<Record>()
}

#[derive(Trace, Finalize)]
struct Options {
    attributes: bool,
    attribute_old: bool,
    filter: Option<Vec<JsString>>,
    character: bool,
    character_old: bool,
    children: bool,
    subtree: bool,
}
fn sequence(v: JsValue, cx: &mut Context) -> JsResult<Option<Vec<JsString>>> {
    if v.is_undefined() {
        return Ok(None);
    }
    let src = v
        .as_object()
        .ok_or_else(|| invalid("Expected attributeFilter sequence"))?;
    let iter = src
        .get(JsSymbol::iterator(), cx)?
        .as_callable()
        .ok_or_else(|| invalid("Not iterable"))?
        .call(&v, &[], cx)?;
    let next = iter
        .as_object()
        .ok_or_else(|| invalid("Invalid iterator"))?
        .get(js_string!("next"), cx)?
        .as_callable()
        .ok_or_else(|| invalid("Missing next"))?;
    let mut values = Vec::new();
    loop {
        let result = next
            .call(&iter, &[], cx)?
            .as_object()
            .ok_or_else(|| invalid("Expected iterator result"))?;
        if result.get(js_string!("done"), cx)?.to_boolean() {
            break;
        }
        values.push(result.get(js_string!("value"), cx)?.to_string(cx)?);
    }
    Ok(Some(values))
}
fn options(v: &JsValue, cx: &mut Context) -> JsResult<Options> {
    let d = v
        .as_object()
        .ok_or_else(|| invalid("Expected MutationObserverInit"))?;
    // Web IDL reads dictionary members lexicographically. Presence and
    // falsiness differ for the two implicit observation types.
    let filter = sequence(d.get(js_string!("attributeFilter"), cx)?, cx)?;
    let old_a = d.get(js_string!("attributeOldValue"), cx)?;
    let attrs = d.get(js_string!("attributes"), cx)?;
    let chars = d.get(js_string!("characterData"), cx)?;
    let old_c = d.get(js_string!("characterDataOldValue"), cx)?;
    let children = d.get(js_string!("childList"), cx)?.to_boolean();
    let subtree = d.get(js_string!("subtree"), cx)?.to_boolean();
    let attributes =
        attrs.to_boolean() || attrs.is_undefined() && (!old_a.is_undefined() || filter.is_some());
    let character = chars.to_boolean() || chars.is_undefined() && !old_c.is_undefined();
    if !attributes && (old_a.to_boolean() || filter.is_some()) {
        return Err(invalid("Attributes observation disabled"));
    }
    if !character && old_c.to_boolean() {
        return Err(invalid("Character data observation disabled"));
    }
    if !(attributes || character || children) {
        return Err(invalid("No mutation type selected"));
    }
    Ok(Options {
        attributes,
        attribute_old: old_a.to_boolean(),
        filter,
        character,
        character_old: old_c.to_boolean(),
        children,
        subtree,
    })
}

// Nodes keep observers alive. The reverse edge is weak so an idle observer
// cannot keep removed targets alive. Transient edges expire before delivery.
#[derive(Trace, Finalize)]
pub(super) struct Registration {
    target: JsObject,
    observer: JsObject,
    options: Options,
}
#[derive(Trace, Finalize, JsData)]
struct Observer {
    callback: JsObject,
    priority: u64,
    registrations: Vec<WeakGc<Registration>>,
    transient: Vec<(JsObject, Gc<Registration>)>,
    records: Vec<JsObject>,
}

fn unregister(target: &JsObject, reg: &Gc<Registration>) {
    update(target, |n| n.registrations.retain(|r| !Gc::ptr_eq(reg, r)))
}
impl Observer {
    fn clear_transient(&mut self, only: Option<&JsObject>) {
        self.transient.retain(|(target, reg)| {
            if only.is_some_and(|o| *o != reg.target) {
                return true;
            }
            unregister(target, reg);
            false
        });
    }
    fn remove(&mut self, only: Option<&JsObject>) {
        self.clear_transient(only);
        self.registrations.retain(|weak| {
            let Some(reg) = weak.upgrade() else {
                return false;
            };
            if only.is_some_and(|o| *o != reg.target) {
                return true;
            }
            unregister(&reg.target, &reg);
            false
        });
    }
    fn take(&mut self, cx: &mut Context) -> JsValue {
        JsArray::from_iter(
            std::mem::take(&mut self.records)
                .into_iter()
                .map(JsValue::from),
            cx,
        )
        .into()
    }
}
fn observer(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Observer>())
        .ok_or_else(|| invalid("Expected MutationObserver"))
}
impl Class for Observer {
    const NAME: &'static str = "MutationObserver";
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let callback = required(args, 0)?
            .as_callable()
            .ok_or_else(|| invalid("Expected a callable observer"))?;
        let q = queue(cx);
        q.serial += 1;
        Ok(Self {
            callback,
            priority: q.serial,
            registrations: vec![],
            transient: vec![],
            records: vec![],
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class
            .method(
                js_string!("observe"),
                1,
                NativeFunction::from_fn_ptr(|this, args, cx| {
                    let obj = observer(this)?;
                    let target = node(required(args, 0)?)?;
                    let options = options(args.get_or_undefined(1), cx)?;
                    let reg = Gc::new(Registration {
                        target: target.clone(),
                        observer: obj.clone(),
                        options,
                    });
                    let mut obs = obj.downcast_mut::<Observer>().unwrap();
                    obs.remove(Some(&target));
                    obs.registrations.push(WeakGc::new(&reg));
                    update(&target, |n| n.registrations.push(reg));
                    Ok(JsValue::undefined())
                }),
            )
            .method(
                js_string!("disconnect"),
                0,
                NativeFunction::from_fn_ptr(|this, _, _| {
                    let obj = observer(this)?;
                    let mut obs = obj.downcast_mut::<Observer>().unwrap();
                    obs.remove(None);
                    obs.records.clear();
                    Ok(JsValue::undefined())
                }),
            )
            .method(
                js_string!("takeRecords"),
                0,
                NativeFunction::from_fn_ptr(|this, _, cx| {
                    Ok(observer(this)?.downcast_mut::<Observer>().unwrap().take(cx))
                }),
            );
        Ok(())
    }
}

fn activate(obj: &JsObject, cx: &mut Context) {
    let priority = obj.downcast_ref::<Observer>().unwrap().priority;
    let q = queue(cx);
    let first = q.active.is_empty() && q.slots.is_empty();
    q.active.insert(priority, obj.clone());
    if first {
        cx.enqueue_job(PromiseJob::new(deliver).into())
    }
}
pub(super) fn signal_slot(slot: JsObject, cx: &mut Context) {
    let q = queue(cx);
    let first = q.active.is_empty() && q.slots.is_empty();
    if !q.slots.contains(&slot) {
        q.slots.push(slot);
    }
    if first {
        cx.enqueue_job(PromiseJob::new(deliver).into())
    }
}
fn deliver(cx: &mut Context) -> JsResult<JsValue> {
    let slots = std::mem::take(&mut queue(cx).slots);
    // Snapshot the set, not each record queue. An earlier callback may add
    // records to a later observer or disconnect it before its turn.
    for obj in std::mem::take(&mut queue(cx).active).into_values() {
        let (callback, records) = {
            let mut obs = obj.downcast_mut::<Observer>().unwrap();
            obs.clear_transient(None);
            if obs.records.is_empty() {
                continue;
            }
            (obs.callback.clone(), obs.take(cx))
        };
        let this = JsValue::from(obj);
        if let Err(e) = callback.call(&this, &[records, this.clone()], cx) {
            crate::report_exception(e, cx)
        }
    }
    for slot in slots {
        let mut event = Event::new(js_string!("slotchange"), cx);
        event.bubbles = true;
        let object = Event::from_data(event, cx)?;
        dispatch(&slot, &slot, &object, true, cx)?;
    }
    Ok(JsValue::undefined())
}

#[derive(Trace, Finalize, JsData)]
struct Record {
    name: JsString,
    target: JsObject,
    added: JsValue,
    removed: JsValue,
    previous: Option<JsObject>,
    next: Option<JsObject>,
    attribute: Option<JsString>,
    namespace: Option<JsString>,
    old: Option<JsString>,
}
fn nullable_string(text: &Option<JsString>) -> JsValue {
    text.clone().map(Into::into).unwrap_or_else(JsValue::null)
}
impl Class for Record {
    const NAME: &'static str = "MutationRecord";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for key in [
            "type",
            "target",
            "addedNodes",
            "removedNodes",
            "previousSibling",
            "nextSibling",
            "attributeName",
            "attributeNamespace",
            "oldValue",
        ] {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let o = this
                        .as_object()
                        .ok_or_else(|| invalid("Expected MutationRecord"))?;
                    let r = o
                        .downcast_ref::<Record>()
                        .ok_or_else(|| invalid("Expected MutationRecord"))?;
                    Ok(match key {
                        "type" => r.name.clone().into(),
                        "target" => r.target.clone().into(),
                        "addedNodes" => r.added.clone(),
                        "removedNodes" => r.removed.clone(),
                        "previousSibling" => nullable(r.previous.clone()),
                        "nextSibling" => nullable(r.next.clone()),
                        "attributeName" => nullable_string(&r.attribute),
                        "attributeNamespace" => nullable_string(&r.namespace),
                        _ => nullable_string(&r.old),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(getter), None, ACCESS);
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Change<'a> {
    pub added: &'a [JsObject],
    pub removed: &'a [JsObject],
    pub previous: Option<JsObject>,
    pub next: Option<JsObject>,
    pub attribute: Option<&'a str>,
    pub namespace: Option<&'a str>,
    pub old: Option<JsString>,
}
impl Change<'_> {
    fn matches(&self, options: &Options, descendant: bool) -> Option<bool> {
        if descendant && !options.subtree {
            return None;
        }
        if let Some(attr) = self.attribute {
            if !options.attributes
                || options.filter.as_ref().is_some_and(|names| {
                    self.namespace.is_some() || !names.iter().any(|n| n == attr)
                })
            {
                return None;
            }
            Some(options.attribute_old)
        } else if self.old.is_some() {
            options.character.then_some(options.character_old)
        } else {
            options.children.then_some(false)
        }
    }
    pub(super) fn enqueue(self, target: &JsObject, cx: &mut Context) -> JsResult<()> {
        super::cssom::invalidate(cx);
        if self.attribute == Some("media") && select::tag(target, "STYLE") {
            sheets::rules::media_changed(target, cx);
        }
        // Editing a style element's DOM source creates a new sheet. CSSOM
        // edits themselves never change that text or queue a mutation.
        if self.attribute.is_none() || self.attribute == Some("type") {
            if select::tag(target, "STYLE") {
                sheets::rules::detach(target);
            } else if self.old.is_some()
                && let Some(o) = parent(target)
                && select::tag(&o, "STYLE")
            {
                sheets::rules::detach(&o);
            }
        }
        for o in self.removed {
            if select::tag(o, "STYLE") {
                sheets::rules::detach(o);
            }
        }
        if queue(cx).serial == 0 {
            return Ok(());
        }
        let mut interested = BTreeMap::new();
        let mut current = Some(target.clone());
        while let Some(o) = current {
            for reg in get(&o, |n| n.registrations.clone()) {
                let obj = &reg.observer;
                if reg.options.subtree {
                    for child in self.removed {
                        let added = update(child, |n| {
                            if n.registrations.iter().any(|r| Gc::ptr_eq(r, &reg)) {
                                return false;
                            }
                            n.registrations.push(reg.clone());
                            true
                        });
                        if added {
                            obj.downcast_mut::<Observer>()
                                .unwrap()
                                .transient
                                .push((child.clone(), reg.clone()));
                            activate(obj, cx);
                        }
                    }
                }
                if let Some(keep) = self.matches(&reg.options, o != *target) {
                    let priority = obj.downcast_ref::<Observer>().unwrap().priority;
                    interested.entry(priority).or_insert((obj.clone(), false)).1 |= keep;
                }
            }
            current = parent(&o);
        }
        let name = if self.attribute.is_some() {
            "attributes"
        } else if self.old.is_some() {
            "characterData"
        } else {
            "childList"
        };
        let mut cache: [Option<JsObject>; 2] = [None, None];
        for (obj, keep) in interested.into_values() {
            let slot = &mut cache[usize::from(keep && self.old.is_some())];
            if slot.is_none() {
                *slot = Some(Record::from_data(
                    Record {
                        name: JsString::from(name),
                        target: target.clone(),
                        added: lists::snapshot(self.added.to_vec(), cx)?,
                        removed: lists::snapshot(self.removed.to_vec(), cx)?,
                        previous: self.previous.clone(),
                        next: self.next.clone(),
                        attribute: self.attribute.map(JsString::from),
                        namespace: self.namespace.map(JsString::from),
                        old: if keep { self.old.clone() } else { None },
                    },
                    cx,
                )?);
            }
            obj.downcast_mut::<Observer>()
                .unwrap()
                .records
                .push(slot.clone().unwrap());
            activate(&obj, cx);
        }
        Ok(())
    }
}

#[test]
#[ignore = "requires upstream/compare-mutations.sh and pinned Blink sources"]
fn compare_registration() {
    let vectors =
        std::fs::read_to_string(std::env::var("BLINK_MUTATION_VECTORS").unwrap()).unwrap();
    let mut cx = crate::timers::context(true).unwrap();
    super::super::install(&mut cx).unwrap();
    let mut valid = 0;
    for (i, expected) in vectors.lines().enumerate() {
        let mut dict = serde_json::json!({"childList":i/243%2==1,"subtree":i/486==1});
        for (pos, key) in [
            "attributes",
            "attributeOldValue",
            "characterData",
            "characterDataOldValue",
        ]
        .iter()
        .enumerate()
        {
            let value = i / 3usize.pow(pos as u32) % 3;
            if value != 0 {
                dict[*key] = serde_json::json!(value == 2);
            }
        }
        match i / 81 % 3 {
            1 => dict["attributeFilter"] = serde_json::json!([]),
            2 => dict["attributeFilter"] = serde_json::json!(["class"]),
            _ => (),
        }
        let input = JsValue::from_json(&dict, &mut cx).unwrap();
        let Ok(opts) = options(&input, &mut cx) else {
            assert_eq!(expected, "error", "{dict}");
            continue;
        };
        valid += 1;
        let mut actual = String::new();
        for descendant in [false, true] {
            for (name, ns, old) in [
                (None, None, false),
                (None, None, true),
                (Some("class"), None, true),
                (Some("id"), None, true),
                (Some("class"), Some("urn:test"), true),
            ] {
                let change = Change {
                    attribute: name,
                    namespace: ns,
                    old: old.then_some(js_string!("old")),
                    ..Default::default()
                };
                actual.push(match change.matches(&opts, descendant) {
                    None => '0',
                    Some(false) => '1',
                    Some(true) => '2',
                });
            }
        }
        assert_eq!(actual, expected, "{dict}");
    }
    assert_eq!(vectors.lines().count(), 972);
    eprintln!(
        "Blink matched 972 registration configurations, {} delivery decisions",
        valid * 10
    );
}
