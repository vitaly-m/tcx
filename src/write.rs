//! Streaming serialization of the public TCX model.
//!
//! The writer covers every value representable by [`TrainingCenterDatabase`],
//! including the supported TPX and LX extensions. It does not promise a
//! universal full-model round-trip: the existing reader supports only a subset
//! of the model, and some XSD constructs cannot be represented by that model.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Write as IoWrite;
use std::sync::Arc;

use chrono::{DateTime, Datelike, SecondsFormat, Utc};
use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use regex::Regex;
use thiserror::Error;

use crate::types::*;

const TCX_NAMESPACE: &str = "http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2";
const ACTIVITY_EXTENSION_NAMESPACE: &str = "http://www.garmin.com/xmlschemas/ActivityExtension/v2";
const XSI_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// An error produced while validating or streaming a TCX document.
///
/// Model errors contain the field path that could not be serialized. I/O and
/// XML errors retain their original source error.
#[derive(Error, Debug)]
pub enum WriteError {
    #[error("I/O error at '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("XML error at '{path}': {source}")]
    Xml {
        path: String,
        #[source]
        source: quick_xml::Error,
    },
    #[error("invalid model value at '{path}': {message}")]
    Model { path: String, message: String },
}

impl WriteError {
    fn model(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Model {
            path: path.into(),
            message: message.into(),
        }
    }

    /// Returns the document or model field associated with this error.
    pub fn path(&self) -> &str {
        match self {
            Self::Io { path, .. } | Self::Xml { path, .. } | Self::Model { path, .. } => path,
        }
    }
}

fn xml_error(path: &str, error: quick_xml::Error) -> WriteError {
    match error {
        quick_xml::Error::Io(source) => {
            // quick-xml stores I/O errors in an Arc. Usually this is the only
            // owner; retain the original error whenever possible.
            let source = match Arc::try_unwrap(source) {
                Ok(source) => source,
                Err(source) => std::io::Error::new(source.kind(), source.to_string()),
            };
            WriteError::Io {
                path: path.to_string(),
                source,
            }
        }
        source => WriteError::Xml {
            path: path.to_string(),
            source,
        },
    }
}

lazy_static! {
    static ref XML_PART_NUMBER_PATTERN: Regex =
        Regex::new(r"^[\p{Lu}\d]{3}-[\p{Lu}\d]{5}-[\p{Lu}\d]{2}$").unwrap();
}

/// Apply the XML Schema `whiteSpace="collapse"` facet for Token_t-derived
/// values. Only XML whitespace characters participate in this normalization.
fn collapse_xml_token(value: &str) -> String {
    value
        .split(|character| [' ', '\t', '\n', '\r'].contains(&character))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The two lexical views required by the XSD contract. `emitted` is the
/// canonical, unescaped value passed to the XML escaper; `identity` is the
/// value used for XSD key/keyref/unique comparisons.
#[derive(Clone, Debug)]
struct LexicalValue {
    emitted: String,
    identity: String,
}

impl LexicalValue {
    fn string(value: &str, path: &str) -> Result<Self, WriteError> {
        ensure_xml_characters(path, value)?;
        let emitted = value.to_string();
        Ok(Self {
            identity: emitted.clone(),
            emitted,
        })
    }

    fn token(value: &str, path: &str) -> Result<Self, WriteError> {
        ensure_xml_characters(path, value)?;
        let identity = collapse_xml_token(value);
        Ok(Self {
            emitted: identity.clone(),
            identity,
        })
    }
}

fn is_xml_character(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n'
            | '\r'
            | ' '..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}'
    )
}

fn xml_character_error(path: &str, character: char) -> WriteError {
    WriteError::model(
        path,
        format!(
            "character U+{:04X} is forbidden by XML 1.0",
            character as u32
        ),
    )
}

fn ensure_xml_characters(path: &str, value: &str) -> Result<(), WriteError> {
    for character in value.chars() {
        if !is_xml_character(character) {
            return Err(xml_character_error(path, character));
        }
    }
    Ok(())
}

/// Escape once into final XML bytes. Attribute whitespace is encoded as
/// character references so XML attribute normalization cannot change it;
/// text nodes encode CR to prevent XML line-end normalization.
fn escape_xml_value<'a>(
    path: &str,
    value: &'a str,
    attribute: bool,
) -> Result<Cow<'a, str>, WriteError> {
    let mut escaped: Option<String> = None;
    let mut last = 0;
    for (index, character) in value.char_indices() {
        if !is_xml_character(character) {
            return Err(xml_character_error(path, character));
        }
        let replacement = match character {
            '&' => Some("&amp;"),
            '<' => Some("&lt;"),
            '>' => Some("&gt;"),
            '"' => Some("&quot;"),
            '\'' => Some("&apos;"),
            '\t' if attribute => Some("&#x9;"),
            '\n' if attribute => Some("&#xA;"),
            '\r' => Some("&#xD;"),
            _ => None,
        };
        if let Some(replacement) = replacement {
            let output = escaped.get_or_insert_with(|| String::with_capacity(value.len()));
            output.push_str(&value[last..index]);
            output.push_str(replacement);
            last = index + character.len_utf8();
        }
    }
    if let Some(mut output) = escaped {
        output.push_str(&value[last..]);
        Ok(Cow::Owned(output))
    } else {
        Ok(Cow::Borrowed(value))
    }
}

fn escape_xml_attribute<'a>(path: &str, value: &'a str) -> Result<Cow<'a, str>, WriteError> {
    escape_xml_value(path, value, true)
}

fn escape_xml_text<'a>(path: &str, value: &'a str) -> Result<Cow<'a, str>, WriteError> {
    escape_xml_value(path, value, false)
}

fn insert_unique(
    keys: &mut HashMap<String, String>,
    key: String,
    path: String,
    kind: &str,
) -> Result<(), WriteError> {
    if let Some(previous) = keys.get(&key) {
        return Err(WriteError::model(
            path,
            format!("duplicate {}; first defined at '{}'", kind, previous),
        ));
    }
    keys.insert(key, path);
    Ok(())
}

/// Indexes the XSD key/keyref/unique constraints which span the document.
/// Collection is separate from emission so invalid relationships return a
/// contextual model error before any output is written.
#[derive(Default)]
struct DocumentIndex {
    activity_ids: HashMap<String, String>,
    multi_sport_ids: HashMap<String, String>,
    workout_names: HashMap<String, String>,
    course_names: HashMap<String, String>,
    activity_refs: Vec<(String, String)>,
    multi_sport_refs: Vec<(String, String)>,
    workout_refs: Vec<(String, String)>,
    course_refs: Vec<(String, String)>,
}

impl DocumentIndex {
    fn validate(db: &TrainingCenterDatabase) -> Result<(), WriteError> {
        let mut index = Self::default();
        index.collect(db)?;
        index.validate_references()
    }

    fn collect(&mut self, db: &TrainingCenterDatabase) -> Result<(), WriteError> {
        let root = "TrainingCenterDatabase";
        if let Some(folders) = &db.folders {
            self.collect_folders(folders, &field_path(root, "Folders"))?;
        }
        if let Some(list) = &db.activity_list {
            let path = field_path(root, "Activities");
            for (index, activity) in list.activities.iter().enumerate() {
                let activity_path = indexed_path(&field_path(&path, "Activity"), index);
                insert_unique(
                    &mut self.activity_ids,
                    format_datetime(&activity.id, &field_path(&activity_path, "Id"))?,
                    field_path(&activity_path, "Id"),
                    "activity ID",
                )?;
            }
            for (index, session) in list.multi_sport_sessions.iter().enumerate() {
                if let Some(id) = &session.id {
                    let session_path = indexed_path(&field_path(&path, "MultiSportSession"), index);
                    insert_unique(
                        &mut self.multi_sport_ids,
                        format_datetime(id, &field_path(&session_path, "Id"))?,
                        field_path(&session_path, "Id"),
                        "multi-sport session ID",
                    )?;
                }
            }
        }
        if let Some(list) = &db.workout_list {
            let path = field_path(root, "Workouts");
            if let Some(workouts) = &list.workouts {
                for (index, workout) in workouts.iter().enumerate() {
                    let workout_path = indexed_path(&field_path(&path, "Workout"), index);
                    if let Some(name) = &workout.name {
                        let name_path = field_path(&workout_path, "Name");
                        let name = validate_restricted_token(&name_path, name, 15)?;
                        insert_unique(
                            &mut self.workout_names,
                            name.identity,
                            name_path,
                            "workout name",
                        )?;
                    }
                    let mut step_ids = HashMap::new();
                    if let Some(steps) = &workout.steps {
                        for (step_index, step) in steps.iter().enumerate() {
                            let step_path =
                                indexed_path(&field_path(&workout_path, "Step"), step_index);
                            Self::collect_step_ids(step, &step_path, &mut step_ids)?;
                        }
                    }
                }
            }
        }
        if let Some(list) = &db.course_list {
            let path = field_path(root, "Courses");
            if let Some(courses) = &list.cources {
                for (index, course) in courses.iter().enumerate() {
                    if let Some(name) = &course.name {
                        let course_path = indexed_path(&field_path(&path, "Course"), index);
                        let name_path = field_path(&course_path, "Name");
                        let name = validate_restricted_token(&name_path, name, 15)?;
                        insert_unique(
                            &mut self.course_names,
                            name.identity,
                            name_path,
                            "course name",
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    fn collect_folders(&mut self, folders: &Folders, path: &str) -> Result<(), WriteError> {
        if let Some(history) = &folders.history {
            self.collect_history(history, &field_path(path, "History"))?;
        }
        if let Some(workouts) = &folders.workouts {
            self.collect_workout_folders(workouts, &field_path(path, "Workouts"))?;
        }
        if let Some(courses) = &folders.courses {
            self.collect_course_folders(courses, &field_path(path, "Courses"))?;
        }
        Ok(())
    }

    fn collect_history(&mut self, history: &History, path: &str) -> Result<(), WriteError> {
        if let Some(folder) = &history.running {
            self.collect_history_folder(folder, &field_path(path, "Running"))?;
        }
        if let Some(folder) = &history.biking {
            self.collect_history_folder(folder, &field_path(path, "Biking"))?;
        }
        if let Some(folder) = &history.other {
            self.collect_history_folder(folder, &field_path(path, "Other"))?;
        }
        if let Some(folder) = &history.multi_sport {
            self.collect_multi_sport_folder(folder, &field_path(path, "MultiSport"))?;
        }
        Ok(())
    }

    fn collect_history_folder(
        &mut self,
        folder: &HistoryFolder,
        path: &str,
    ) -> Result<(), WriteError> {
        if let Some(name) = &folder.name {
            LexicalValue::string(name, &field_path(path, "Name"))?;
        }
        if let Some(children) = &folder.folders {
            for (index, child) in children.iter().enumerate() {
                let child_path = indexed_path(&field_path(path, "Folder"), index);
                self.collect_history_folder(child, &child_path)?;
            }
        }
        if let Some(refs) = &folder.activity_refs {
            for (index, id) in refs.iter().enumerate() {
                let ref_path = indexed_path(&field_path(path, "ActivityRef"), index);
                self.activity_refs.push((
                    format_datetime(id, &field_path(&ref_path, "Id"))?,
                    field_path(&ref_path, "Id"),
                ));
            }
        }
        Ok(())
    }

    fn collect_multi_sport_folder(
        &mut self,
        folder: &MultiSportFolder,
        path: &str,
    ) -> Result<(), WriteError> {
        if let Some(name) = &folder.name {
            LexicalValue::string(name, &field_path(path, "Name"))?;
        }
        if let Some(children) = &folder.folders {
            for (index, child) in children.iter().enumerate() {
                let child_path = indexed_path(&field_path(path, "Folder"), index);
                self.collect_multi_sport_folder(child, &child_path)?;
            }
        }
        if let Some(refs) = &folder.multisport_activity_refs {
            for (index, id) in refs.iter().enumerate() {
                let ref_path = indexed_path(&field_path(path, "MultisportActivityRef"), index);
                self.multi_sport_refs.push((
                    format_datetime(id, &field_path(&ref_path, "Id"))?,
                    field_path(&ref_path, "Id"),
                ));
            }
        }
        Ok(())
    }

    fn collect_workout_folders(
        &mut self,
        folders: &Workouts,
        path: &str,
    ) -> Result<(), WriteError> {
        if let Some(folder) = &folders.running {
            self.collect_workout_folder(folder, &field_path(path, "Running"))?;
        }
        if let Some(folder) = &folders.biking {
            self.collect_workout_folder(folder, &field_path(path, "Biking"))?;
        }
        if let Some(folder) = &folders.other {
            self.collect_workout_folder(folder, &field_path(path, "Other"))?;
        }
        Ok(())
    }

    fn collect_workout_folder(
        &mut self,
        folder: &WorkoutFolder,
        path: &str,
    ) -> Result<(), WriteError> {
        if let Some(name) = &folder.name {
            LexicalValue::string(name, &field_path(path, "Name"))?;
        }
        // WorkoutFolder_t declares SubFolderNamesMustBeUnique for direct
        // child Folder elements at every nesting level.
        let mut child_names = HashMap::new();
        if let Some(children) = &folder.folders {
            for (index, child) in children.iter().enumerate() {
                let child_path = indexed_path(&field_path(path, "Folder"), index);
                if let Some(name) = &child.name {
                    let name_path = field_path(&child_path, "Name");
                    let name = LexicalValue::string(name, &name_path)?;
                    insert_unique(
                        &mut child_names,
                        name.identity,
                        name_path,
                        "workout folder name",
                    )?;
                }
                self.collect_workout_folder(child, &child_path)?;
            }
        }
        if let Some(refs) = &folder.workout_name_refs {
            for (index, id) in refs.iter().enumerate() {
                let ref_path = indexed_path(&field_path(path, "WorkoutNameRef"), index);
                let id_path = field_path(&ref_path, "Id");
                let id = validate_restricted_token(&id_path, id, 15)?;
                self.workout_refs.push((id.identity, id_path));
            }
        }
        Ok(())
    }

    fn collect_course_folders(&mut self, folders: &Courses, path: &str) -> Result<(), WriteError> {
        if let Some(folder) = &folders.course_folder {
            self.collect_course_folder(folder, &field_path(path, "CourseFolder"))?;
        }
        Ok(())
    }

    fn collect_course_folder(
        &mut self,
        folder: &CourseFolder,
        path: &str,
    ) -> Result<(), WriteError> {
        if let Some(name) = &folder.name {
            LexicalValue::string(name, &field_path(path, "Name"))?;
        }
        if let Some(children) = &folder.folders {
            for (index, child) in children.iter().enumerate() {
                let child_path = indexed_path(&field_path(path, "Folder"), index);
                self.collect_course_folder(child, &child_path)?;
            }
        }
        if let Some(refs) = &folder.course_name_refs {
            for (index, id) in refs.iter().enumerate() {
                let ref_path = indexed_path(&field_path(path, "CourseNameRef"), index);
                let id_path = field_path(&ref_path, "Id");
                let id = validate_restricted_token(&id_path, id, 15)?;
                self.course_refs.push((id.identity, id_path));
            }
        }
        Ok(())
    }

    fn collect_step_ids(
        step: &StepType,
        path: &str,
        seen: &mut HashMap<String, String>,
    ) -> Result<(), WriteError> {
        match step {
            StepType::Step(step) => {
                if let Some(id) = step.step_id {
                    insert_unique(seen, id.to_string(), field_path(path, "StepId"), "step ID")?;
                }
            }
            StepType::Repeat(repeat) => {
                if let Some(id) = repeat.step_id {
                    insert_unique(seen, id.to_string(), field_path(path, "StepId"), "step ID")?;
                }
                if let Some(children) = &repeat.children {
                    for (index, child) in children.iter().enumerate() {
                        let child_path = indexed_path(&field_path(path, "Child"), index);
                        Self::collect_step_ids(child, &child_path, seen)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_references(&self) -> Result<(), WriteError> {
        Self::validate_reference_set(&self.activity_ids, &self.activity_refs, "ActivityRef")?;
        Self::validate_reference_set(
            &self.multi_sport_ids,
            &self.multi_sport_refs,
            "MultisportActivityRef",
        )?;
        Self::validate_reference_set(&self.workout_names, &self.workout_refs, "WorkoutNameRef")?;
        Self::validate_reference_set(&self.course_names, &self.course_refs, "CourseNameRef")?;
        Ok(())
    }

    fn validate_reference_set(
        keys: &HashMap<String, String>,
        refs: &[(String, String)],
        element: &str,
    ) -> Result<(), WriteError> {
        for (key, path) in refs {
            if !keys.contains_key(key) {
                return Err(WriteError::model(
                    path.clone(),
                    format!("{}.Id '{}' has no matching key", element, key),
                ));
            }
        }
        Ok(())
    }
}

struct StreamWriter<'a, W: IoWrite> {
    inner: quick_xml::Writer<&'a mut W>,
}

impl<'a, W: IoWrite> StreamWriter<'a, W> {
    fn new(output: &'a mut W) -> Self {
        Self {
            inner: quick_xml::Writer::new(output),
        }
    }

    fn event(&mut self, event: Event<'_>, path: &str) -> Result<(), WriteError> {
        self.inner
            .write_event(event)
            .map_err(|error| xml_error(path, error))
    }

    fn start(&mut self, name: &str, path: &str) -> Result<(), WriteError> {
        self.event(Event::Start(BytesStart::new(name)), path)
    }

    fn start_attrs(
        &mut self,
        name: &str,
        attrs: &[(&str, &str)],
        path: &str,
    ) -> Result<(), WriteError> {
        let mut start = BytesStart::new(name);
        for (key, value) in attrs {
            let escaped = escape_xml_attribute(&field_path(path, key), value)?;
            // Raw Attribute bytes prevent quick-xml from escaping the character
            // references produced above a second time.
            start.push_attribute(Attribute::from(((*key).as_bytes(), escaped.as_bytes())));
        }
        self.event(Event::Start(start), path)
    }

    fn end(&mut self, name: &str, path: &str) -> Result<(), WriteError> {
        self.event(Event::End(BytesEnd::new(name)), path)
    }

    fn flush(&mut self, path: &str) -> Result<(), WriteError> {
        self.inner
            .get_mut()
            .flush()
            .map_err(|source| WriteError::Io {
                path: path.to_string(),
                source,
            })
    }

    fn text(&mut self, path: &str, value: &str) -> Result<(), WriteError> {
        let escaped = escape_xml_text(path, value)?;
        self.event(Event::Text(BytesText::from_escaped(escaped)), path)
    }

    fn element(&mut self, path: &str, name: &str, value: &str) -> Result<(), WriteError> {
        self.start(name, path)?;
        self.text(&field_path(path, name), value)?;
        self.end(name, path)
    }

    fn required_string(&mut self, path: &str, name: &str, value: &str) -> Result<(), WriteError> {
        if value.is_empty() {
            return Err(WriteError::model(
                field_path(path, name),
                "required text must not be empty",
            ));
        }
        self.element(path, name, value)
    }

    fn optional_string(
        &mut self,
        path: &str,
        name: &str,
        value: &Option<String>,
    ) -> Result<(), WriteError> {
        if let Some(value) = value {
            self.element(path, name, value)?;
        }
        Ok(())
    }

    fn float(&mut self, path: &str, name: &str, value: f64) -> Result<(), WriteError> {
        ensure_finite(&field_path(path, name), value)?;
        self.element(path, name, &value.to_string())
    }

    fn optional_float(
        &mut self,
        path: &str,
        name: &str,
        value: &Option<f64>,
    ) -> Result<(), WriteError> {
        if let Some(value) = value {
            self.float(path, name, *value)?;
        }
        Ok(())
    }
}

fn field_path(path: &str, field: &str) -> String {
    format!("{}.{}", path, field)
}

fn indexed_path(path: &str, index: usize) -> String {
    format!("{}[{}]", path, index)
}

fn required<'a, T>(value: &'a Option<T>, path: &str) -> Result<&'a T, WriteError> {
    value
        .as_ref()
        .ok_or_else(|| WriteError::model(path, "required value is missing"))
}

fn ensure_finite(path: &str, value: f64) -> Result<(), WriteError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(WriteError::model(
            path,
            "floating-point value must be finite",
        ))
    }
}

fn xsd_year(value: &DateTime<Utc>, path: &str) -> Result<String, WriteError> {
    let year = value.year();
    if year == 0 {
        return Err(WriteError::model(
            path,
            "XSD date/dateTime does not allow year 0000",
        ));
    }
    if year < 0 {
        // XSD permits negative years, with at least four digits after the sign.
        Ok(format!("-{:04}", year.unsigned_abs()))
    } else if year <= 9_999 {
        Ok(format!("{:04}", year))
    } else {
        // RFC3339 adds '+', but XSD's expanded-year lexical form does not.
        Ok(year.to_string())
    }
}

fn replace_xsd_year(formatted: &str, year: &str, path: &str) -> Result<String, WriteError> {
    let sign_len = usize::from(matches!(
        formatted.as_bytes().first(),
        Some(b'+') | Some(b'-')
    ));
    let separator = formatted[sign_len..]
        .find('-')
        .map(|index| sign_len + index)
        .ok_or_else(|| WriteError::model(path, "could not locate the XSD year boundary"))?;
    Ok(format!("{}{}", year, &formatted[separator..]))
}

fn format_datetime(value: &DateTime<Utc>, path: &str) -> Result<String, WriteError> {
    // AutoSi retains milliseconds/microseconds/nanoseconds when present and
    // uses Z for the UTC offset. Replace only the year to retain that precision.
    let year = xsd_year(value, path)?;
    let formatted = value.to_rfc3339_opts(SecondsFormat::AutoSi, true);
    replace_xsd_year(&formatted, &year, path)
}

fn format_date(value: &DateTime<Utc>, path: &str) -> Result<String, WriteError> {
    // These two XSD attributes/elements have type xsd:date, not dateTime.
    let year = xsd_year(value, path)?;
    Ok(format!("{}-{:02}-{:02}", year, value.month(), value.day()))
}

fn sport_name(value: &Sport) -> &'static str {
    match value {
        Sport::Running => "Running",
        Sport::Biking => "Biking",
        Sport::Other => "Other",
    }
}

fn intensity_name(value: &Intensity) -> &'static str {
    match value {
        Intensity::Active => "Active",
        Intensity::Resting => "Resting",
    }
}

fn trigger_method_name(value: &TriggerMethod) -> &'static str {
    match value {
        TriggerMethod::Manual => "Manual",
        TriggerMethod::Distance => "Distance",
        TriggerMethod::Location => "Location",
        TriggerMethod::Time => "Time",
        TriggerMethod::HeartRate => "HeartRate",
    }
}

fn sensor_state_name(value: &SensorState) -> &'static str {
    match value {
        SensorState::Present => "Present",
        SensorState::Absent => "Absent",
    }
}

fn build_type_name(value: &BuildType) -> &'static str {
    match value {
        BuildType::Internal => "Internal",
        BuildType::Alpha => "Alpha",
        BuildType::Beta => "Beta",
        BuildType::Release => "Release",
    }
}

fn training_type_name(value: &TrainingType) -> &'static str {
    match value {
        TrainingType::Workout => "Workout",
        TrainingType::Course => "Course",
    }
}

fn speed_type_name(value: &SpeedType) -> &'static str {
    match value {
        SpeedType::Pace => "Pace",
        SpeedType::Speed => "Speed",
    }
}

fn cadence_sensor_name(value: &CadenceSensorType) -> &'static str {
    match value {
        CadenceSensorType::Footpod => "Footpod",
        CadenceSensorType::Bike => "Bike",
    }
}

fn course_point_type_name(value: &CoursePointType) -> &'static str {
    match value {
        CoursePointType::Generic => "Generic",
        CoursePointType::Summit => "Summit",
        CoursePointType::Valley => "Valley",
        CoursePointType::Water => "Water",
        CoursePointType::Food => "Food",
        CoursePointType::Danger => "Danger",
        CoursePointType::Left => "Left",
        CoursePointType::Right => "Right",
        CoursePointType::Straight => "Straight",
        CoursePointType::FirstAid => "First Aid",
        CoursePointType::Category4 => "4th Category",
        CoursePointType::Category3 => "3rd Category",
        CoursePointType::Category2 => "2nd Category",
        CoursePointType::Category1 => "1st Category",
        CoursePointType::HorsCategory => "Hors Category",
        CoursePointType::Sprint => "Sprint",
    }
}

/// Write a complete TCX XML document to a streaming destination.
///
/// The input is borrowed and output is emitted incrementally; callers do not
/// need to construct an in-memory XML `String`. The writer covers all values
/// representable by the public model, including TPX/LX extensions, but
/// `full_model` is write coverage rather than a universal round-trip guarantee.
/// `xsd:string` attributes preserve tab/LF/CR through numeric character references,
/// and text nodes preserve CR through `&#xD;`. Token_t-derived values are collapsed
/// once for validation, identity, and emission; their raw lexical whitespace is not
/// preserved. XML-1.0-forbidden characters produce a contextual model error.
/// XSD date/dateTime values reject year 0000; expanded positive years omit the
/// RFC3339 `+` prefix, while negative years use the XSD lexical form.
/// See the crate README for the supported reader subset and model limitations.
///
/// ```
/// let db = quick_tcx::TrainingCenterDatabase {
///     folders: None,
///     activity_list: None,
///     workout_list: None,
///     course_list: None,
///     author: None,
/// };
/// let mut xml = Vec::new();
/// quick_tcx::write(&db, &mut xml).unwrap();
/// let xml = String::from_utf8(xml).unwrap();
/// assert!(xml.contains("<TrainingCenterDatabase"));
/// ```
pub fn write<W: IoWrite>(db: &TrainingCenterDatabase, output: &mut W) -> Result<(), WriteError> {
    DocumentIndex::validate(db)?;
    let mut writer = StreamWriter::new(output);
    let path = "TrainingCenterDatabase";
    writer.event(
        Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)),
        path,
    )?;
    writer.start_attrs(
        "TrainingCenterDatabase",
        &[("xmlns", TCX_NAMESPACE), ("xmlns:xsi", XSI_NAMESPACE)],
        path,
    )?;
    write_database(&mut writer, db, path)?;
    writer.end("TrainingCenterDatabase", path)?;
    writer.flush(path)
}

fn write_database<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    db: &TrainingCenterDatabase,
    path: &str,
) -> Result<(), WriteError> {
    if let Some(folders) = &db.folders {
        write_folders(writer, folders, &field_path(path, "Folders"))?;
    }
    if let Some(activities) = &db.activity_list {
        write_activity_list(writer, activities, &field_path(path, "Activities"))?;
    }
    if let Some(workouts) = &db.workout_list {
        write_workout_list(writer, workouts, &field_path(path, "Workouts"))?;
    }
    if let Some(courses) = &db.course_list {
        write_course_list(writer, courses, &field_path(path, "Courses"))?;
    }
    if let Some(author) = &db.author {
        write_source(writer, author, "Author", &field_path(path, "Author"))?;
    }
    Ok(())
}

fn write_activity_list<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    list: &ActivityList,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Activities", path)?;
    for (index, activity) in list.activities.iter().enumerate() {
        write_activity(
            writer,
            activity,
            &indexed_path(&field_path(path, "Activity"), index),
        )?;
    }
    for (index, session) in list.multi_sport_sessions.iter().enumerate() {
        write_multi_sport_session(
            writer,
            session,
            &indexed_path(&field_path(path, "MultiSportSession"), index),
        )?;
    }
    writer.end("Activities", path)
}

fn write_activity<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    activity: &Activity,
    path: &str,
) -> Result<(), WriteError> {
    if activity.laps.is_empty() {
        return Err(WriteError::model(
            field_path(path, "Lap"),
            "an activity requires at least one lap",
        ));
    }
    writer.start_attrs("Activity", &[("Sport", sport_name(&activity.sport))], path)?;
    writer.element(
        path,
        "Id",
        &format_datetime(&activity.id, &field_path(path, "Id"))?,
    )?;
    for (index, lap) in activity.laps.iter().enumerate() {
        write_activity_lap(
            writer,
            lap,
            "Lap",
            &indexed_path(&field_path(path, "Lap"), index),
        )?;
    }
    writer.optional_string(path, "Notes", &activity.notes)?;
    if let Some(training) = &activity.training {
        write_training(writer, training, &field_path(path, "Training"))?;
    }
    if let Some(creator) = &activity.creator {
        write_source(writer, creator, "Creator", &field_path(path, "Creator"))?;
    }
    writer.end("Activity", path)
}

fn write_activity_lap<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    lap: &ActivityLap,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    ensure_finite(
        &field_path(path, "TotalTimeSeconds"),
        lap.total_time_seconds,
    )?;
    ensure_finite(&field_path(path, "DistanceMeters"), lap.distance_meters)?;
    writer.start_attrs(
        element,
        &[(
            "StartTime",
            &format_datetime(&lap.start_time, &field_path(path, "StartTime"))?,
        )],
        path,
    )?;
    writer.float(path, "TotalTimeSeconds", lap.total_time_seconds)?;
    writer.float(path, "DistanceMeters", lap.distance_meters)?;
    writer.optional_float(path, "MaximumSpeed", &lap.maximum_speed)?;
    writer.element(path, "Calories", &lap.calories.to_string())?;
    if let Some(value) = lap.average_heart_rate_bpm {
        write_heart_rate(writer, path, "AverageHeartRateBpm", value, false)?;
    }
    if let Some(value) = lap.maximum_heart_rate_bpm {
        write_heart_rate(writer, path, "MaximumHeartRateBpm", value, false)?;
    }
    writer.element(path, "Intensity", intensity_name(&lap.intensity))?;
    if let Some(value) = lap.cadence {
        write_cadence(writer, path, "Cadence", value)?;
    }
    writer.element(
        path,
        "TriggerMethod",
        trigger_method_name(&lap.trigger_method),
    )?;
    if !lap.track_points.is_empty() {
        write_track(writer, &lap.track_points, &field_path(path, "Track"))?;
    }
    writer.optional_string(path, "Notes", &lap.notes)?;
    if let Some(extension) = &lap.extension {
        write_lap_extensions(writer, extension, &field_path(path, "Extensions"))?;
    }
    writer.end(element, path)
}

fn write_track<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    points: &[TrackPoint],
    path: &str,
) -> Result<(), WriteError> {
    if points.is_empty() {
        return Err(WriteError::model(
            path,
            "a Track requires at least one Trackpoint",
        ));
    }
    writer.start("Track", path)?;
    for (index, point) in points.iter().enumerate() {
        write_track_point(
            writer,
            point,
            &indexed_path(&field_path(path, "Trackpoint"), index),
        )?;
    }
    writer.end("Track", path)
}

fn write_track_point<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    point: &TrackPoint,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Trackpoint", path)?;
    writer.element(
        path,
        "Time",
        &format_datetime(&point.time, &field_path(path, "Time"))?,
    )?;
    if let Some(position) = &point.position {
        write_position(writer, position, "Position", &field_path(path, "Position"))?;
    }
    writer.optional_float(path, "AltitudeMeters", &point.altitude_meters)?;
    writer.optional_float(path, "DistanceMeters", &point.distance_meters)?;
    if let Some(value) = point.heart_rate_bpm {
        write_heart_rate(writer, path, "HeartRateBpm", value, false)?;
    }
    if let Some(value) = point.cadence {
        write_cadence(writer, path, "Cadence", value)?;
    }
    if let Some(state) = &point.sensor_state {
        writer.element(path, "SensorState", sensor_state_name(state))?;
    }
    if let Some(extension) = &point.extension {
        write_trackpoint_extensions(writer, extension, &field_path(path, "Extensions"))?;
    }
    writer.end("Trackpoint", path)
}

fn write_position<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    position: &Position,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    let latitude_path = field_path(path, "LatitudeDegrees");
    let longitude_path = field_path(path, "LongitudeDegrees");
    ensure_finite(&latitude_path, position.latitude_degrees)?;
    ensure_finite(&longitude_path, position.longitude_degrees)?;
    if !(-90.0..=90.0).contains(&position.latitude_degrees) {
        return Err(WriteError::model(
            latitude_path,
            "latitude must be between -90 and 90",
        ));
    }
    if !(-180.0..180.0).contains(&position.longitude_degrees) {
        return Err(WriteError::model(
            longitude_path,
            "longitude must be at least -180 and less than 180",
        ));
    }
    writer.start(element, path)?;
    writer.float(path, "LatitudeDegrees", position.latitude_degrees)?;
    writer.float(path, "LongitudeDegrees", position.longitude_degrees)?;
    writer.end(element, path)
}

fn write_heart_rate<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    path: &str,
    name: &str,
    value: u8,
    typed: bool,
) -> Result<(), WriteError> {
    if value == 0 {
        return Err(WriteError::model(
            field_path(path, name),
            "heart rate must be greater than zero",
        ));
    }
    if typed {
        writer.start_attrs(name, &[("xsi:type", "HeartRateInBeatsPerMinute_t")], path)?;
    } else {
        writer.start(name, path)?;
    }
    writer.element(path, "Value", &value.to_string())?;
    writer.end(name, path)
}

fn write_cadence<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    path: &str,
    name: &str,
    value: u8,
) -> Result<(), WriteError> {
    if value > 254 {
        return Err(WriteError::model(
            field_path(path, name),
            "cadence must not exceed 254",
        ));
    }
    writer.element(path, name, &value.to_string())
}

fn write_trackpoint_extensions<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    extension: &ActivityTrackPointExtension,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Extensions", path)?;
    let extension_path = field_path(path, "TPX");
    let mut attrs = vec![("xmlns", ACTIVITY_EXTENSION_NAMESPACE)];
    if let Some(sensor) = &extension.cadence_sensor {
        attrs.push(("CadenceSensor", cadence_sensor_name(sensor)));
    }
    writer.start_attrs("TPX", &attrs, &extension_path)?;
    writer.optional_float(&extension_path, "Speed", &extension.speed)?;
    if let Some(value) = extension.run_cadence {
        write_cadence(writer, &extension_path, "RunCadence", value)?;
    }
    if let Some(value) = extension.watts {
        writer.element(&extension_path, "Watts", &value.to_string())?;
    }
    writer.end("TPX", &extension_path)?;
    writer.end("Extensions", path)
}

fn write_lap_extensions<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    extension: &ActivityLapExtension,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Extensions", path)?;
    let extension_path = field_path(path, "LX");
    writer.start_attrs(
        "LX",
        &[("xmlns", ACTIVITY_EXTENSION_NAMESPACE)],
        &extension_path,
    )?;
    writer.optional_float(&extension_path, "AvgSpeed", &extension.avg_speed)?;
    if let Some(value) = extension.max_bike_cadence {
        write_cadence(writer, &extension_path, "MaxBikeCadence", value)?;
    }
    if let Some(value) = extension.avg_run_cadence {
        write_cadence(writer, &extension_path, "AvgRunCadence", value)?;
    }
    if let Some(value) = extension.max_run_cadence {
        write_cadence(writer, &extension_path, "MaxRunCadence", value)?;
    }
    if let Some(value) = extension.steps {
        writer.element(&extension_path, "Steps", &value.to_string())?;
    }
    if let Some(value) = extension.avg_watts {
        writer.element(&extension_path, "AvgWatts", &value.to_string())?;
    }
    if let Some(value) = extension.max_watts {
        writer.element(&extension_path, "MaxWatts", &value.to_string())?;
    }
    writer.end("LX", &extension_path)?;
    writer.end("Extensions", path)
}

fn write_source<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    source: &SourceType,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    match source {
        SourceType::Application(application) => {
            let lexical = validate_application(application, path)?;
            writer.start_attrs(element, &[("xsi:type", "Application_t")], path)?;
            write_application(writer, application, path, &lexical)?;
        }
        SourceType::Device(device) => {
            let name = LexicalValue::token(&device.name, &field_path(path, "Name"))?;
            writer.start_attrs(element, &[("xsi:type", "Device_t")], path)?;
            write_device(writer, device, path, &name)?;
        }
    }
    writer.end(element, path)
}

struct ApplicationLexical {
    name: LexicalValue,
    lang_id: LexicalValue,
    part_number: LexicalValue,
}

fn validate_application(
    application: &Application,
    path: &str,
) -> Result<ApplicationLexical, WriteError> {
    if application.name.is_empty() {
        return Err(WriteError::model(
            field_path(path, "Name"),
            "required text must not be empty",
        ));
    }

    // AbstractSource_t.Name, LangID_t, and PartNumber_t derive from Token_t,
    // whose whiteSpace facet is collapse. Validate the normalized lexical
    // value, not the raw string passed through validator's derive implementation.
    let name = LexicalValue::token(&application.name, &field_path(path, "Name"))?;
    let lang_id = LexicalValue::token(&application.lang_id, &field_path(path, "LangID"))?;
    if lang_id.identity.chars().count() != 2 {
        return Err(WriteError::model(
            field_path(path, "LangID"),
            "language id must contain exactly two characters after whitespace collapse",
        ));
    }
    let part_number =
        LexicalValue::token(&application.part_number, &field_path(path, "PartNumber"))?;
    if !XML_PART_NUMBER_PATTERN.is_match(&part_number.identity) {
        return Err(WriteError::model(
            field_path(path, "PartNumber"),
            "part number must fully match XXX-XXXXX-XX after whitespace collapse",
        ));
    }
    Ok(ApplicationLexical {
        name,
        lang_id,
        part_number,
    })
}

fn write_application<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    application: &Application,
    path: &str,
    lexical: &ApplicationLexical,
) -> Result<(), WriteError> {
    writer.required_string(path, "Name", &lexical.name.emitted)?;
    write_build(writer, &application.build, &field_path(path, "Build"))?;
    writer.required_string(path, "LangID", &lexical.lang_id.emitted)?;
    writer.required_string(path, "PartNumber", &lexical.part_number.emitted)?;
    Ok(())
}

fn write_device<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    device: &Device,
    path: &str,
    name: &LexicalValue,
) -> Result<(), WriteError> {
    writer.required_string(path, "Name", &name.emitted)?;
    writer.element(path, "UnitId", &device.unit_id.to_string())?;
    writer.element(path, "ProductID", &device.product_id.to_string())?;
    write_version(writer, &device.version, &field_path(path, "Version"))
}

fn write_build<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    build: &Build,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Build", path)?;
    write_version(writer, &build.version, &field_path(path, "Version"))?;
    if let Some(build_type) = &build.build_type {
        writer.element(path, "Type", build_type_name(build_type))?;
    }
    if let Some(time) = &build.time {
        let time = LexicalValue::token(time, &field_path(path, "Time"))?;
        writer.element(path, "Time", &time.emitted)?;
    }
    if let Some(builder) = &build.builder {
        let builder = LexicalValue::token(builder, &field_path(path, "Builder"))?;
        writer.element(path, "Builder", &builder.emitted)?;
    }
    writer.end("Build", path)
}

fn write_version<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    version: &Version,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Version", path)?;
    writer.element(path, "VersionMajor", &version.version_major.to_string())?;
    writer.element(path, "VersionMinor", &version.version_minor.to_string())?;
    if let Some(value) = version.build_major {
        writer.element(path, "BuildMajor", &value.to_string())?;
    }
    if let Some(value) = version.build_minor {
        writer.element(path, "BuildMinor", &value.to_string())?;
    }
    writer.end("Version", path)
}

fn write_training<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    training: &Training,
    path: &str,
) -> Result<(), WriteError> {
    writer.start_attrs(
        "Training",
        &[(
            "VirtualPartner",
            if training.virtual_partner {
                "true"
            } else {
                "false"
            },
        )],
        path,
    )?;
    if let Some(results) = &training.quick_workout_results {
        write_quick_workout(writer, results, &field_path(path, "QuickWorkoutResults"))?;
    }
    if let Some(plan) = &training.plan {
        write_plan(writer, plan, &field_path(path, "Plan"))?;
    }
    writer.end("Training", path)
}

fn write_quick_workout<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    results: &QuickWorkout,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("QuickWorkoutResults", path)?;
    writer.float(path, "TotalTimeSeconds", results.total_time_seconds)?;
    writer.float(path, "DistanceMeters", results.distance_meters)?;
    writer.end("QuickWorkoutResults", path)
}

fn write_plan<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    plan: &Plan,
    path: &str,
) -> Result<(), WriteError> {
    let name = match &plan.name {
        Some(name) => Some(validate_restricted_token(
            &field_path(path, "Name"),
            name,
            15,
        )?),
        None => None,
    };
    writer.start_attrs(
        "Plan",
        &[
            ("Type", training_type_name(&plan.training_type)),
            (
                "IntervalWorkout",
                if plan.interval_workout {
                    "true"
                } else {
                    "false"
                },
            ),
        ],
        path,
    )?;
    if let Some(name) = &name {
        writer.element(path, "Name", &name.emitted)?;
    }
    writer.end("Plan", path)
}

fn validate_restricted_token(
    path: &str,
    value: &str,
    maximum: usize,
) -> Result<LexicalValue, WriteError> {
    let value = LexicalValue::token(value, path)?;
    let length = value.identity.chars().count();
    if length == 0 || length > maximum {
        Err(WriteError::model(
            path,
            format!("collapsed token length must be between 1 and {}", maximum),
        ))
    } else {
        Ok(value)
    }
}

fn write_workout_list<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    list: &WorkoutList,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Workouts", path)?;
    if let Some(workouts) = &list.workouts {
        for (index, workout) in workouts.iter().enumerate() {
            write_workout(
                writer,
                workout,
                &indexed_path(&field_path(path, "Workout"), index),
            )?;
        }
    }
    writer.end("Workouts", path)
}

fn write_workout<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    workout: &Workout,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&workout.name, &field_path(path, "Name"))?;
    let name = validate_restricted_token(&field_path(path, "Name"), name, 15)?;
    let sport = required(&workout.sport, &field_path(path, "Sport"))?;
    let steps = required(&workout.steps, &field_path(path, "Step"))?;
    if steps.is_empty() {
        return Err(WriteError::model(
            field_path(path, "Step"),
            "a workout requires at least one step",
        ));
    }
    writer.start_attrs("Workout", &[("Sport", sport_name(sport))], path)?;
    writer.element(path, "Name", &name.emitted)?;
    for (index, step) in steps.iter().enumerate() {
        write_step_type(
            writer,
            step,
            &indexed_path(&field_path(path, "Step"), index),
            "Step",
        )?;
    }
    if let Some(scheduled_on) = &workout.scheduled_on {
        writer.element(
            path,
            "ScheduledOn",
            &format_date(scheduled_on, &field_path(path, "ScheduledOn"))?,
        )?;
    }
    writer.optional_string(path, "Notes", &workout.notes)?;
    if let Some(creator) = &workout.creator {
        write_source(writer, creator, "Creator", &field_path(path, "Creator"))?;
    }
    writer.end("Workout", path)
}

fn write_step_type<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    step: &StepType,
    path: &str,
    element: &str,
) -> Result<(), WriteError> {
    match step {
        StepType::Step(step) => {
            writer.start_attrs(element, &[("xsi:type", "Step_t")], path)?;
            write_step_contents(writer, step, path)?;
        }
        StepType::Repeat(repeat) => {
            writer.start_attrs(element, &[("xsi:type", "Repeat_t")], path)?;
            write_repeat_contents(writer, repeat, path)?;
        }
    }
    writer.end(element, path)
}

fn write_step_id<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    value: &Option<u8>,
    path: &str,
) -> Result<(), WriteError> {
    let value = required(value, &field_path(path, "StepId"))?;
    if *value == 0 || *value > 20 {
        return Err(WriteError::model(
            field_path(path, "StepId"),
            "step id must be between 1 and 20",
        ));
    }
    writer.element(path, "StepId", &value.to_string())
}

fn write_step_contents<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    step: &Step,
    path: &str,
) -> Result<(), WriteError> {
    write_step_id(writer, &step.step_id, path)?;
    if let Some(name) = &step.name {
        let name = validate_restricted_token(&field_path(path, "Name"), name, 15)?;
        writer.element(path, "Name", &name.emitted)?;
    }
    let duration = required(&step.duration, &field_path(path, "Duration"))?;
    write_duration(writer, duration, &field_path(path, "Duration"))?;
    let intensity = required(&step.intensity, &field_path(path, "Intensity"))?;
    writer.element(path, "Intensity", intensity_name(intensity))?;
    let target = required(&step.target, &field_path(path, "Target"))?;
    write_target(writer, target, &field_path(path, "Target"))
}

fn write_repeat_contents<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    repeat: &Repeat,
    path: &str,
) -> Result<(), WriteError> {
    write_step_id(writer, &repeat.step_id, path)?;
    let repetitions = required(&repeat.repetitions, &field_path(path, "Repetitions"))?;
    if *repetitions < 2 || *repetitions > 99 {
        return Err(WriteError::model(
            field_path(path, "Repetitions"),
            "repetitions must be between 2 and 99",
        ));
    }
    writer.element(path, "Repetitions", &repetitions.to_string())?;
    let children = required(&repeat.children, &field_path(path, "Child"))?;
    if children.is_empty() {
        return Err(WriteError::model(
            field_path(path, "Child"),
            "a repeat requires at least one child",
        ));
    }
    for (index, child) in children.iter().enumerate() {
        write_step_type(
            writer,
            child,
            &indexed_path(&field_path(path, "Child"), index),
            "Child",
        )?;
    }
    Ok(())
}

fn write_duration<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    duration: &Duration,
    path: &str,
) -> Result<(), WriteError> {
    let (type_name, element, value) = match duration {
        Duration::Time(value) => ("Time_t", "Seconds", value.to_string()),
        Duration::Distance(value) => ("Distance_t", "Meters", value.to_string()),
        Duration::HeartRateAbove(value) => {
            writer.start_attrs("Duration", &[("xsi:type", "HeartRateAbove_t")], path)?;
            write_heart_rate(writer, path, "HeartRate", *value, true)?;
            return writer.end("Duration", path);
        }
        Duration::HeartRateBelow(value) => {
            writer.start_attrs("Duration", &[("xsi:type", "HeartRateBelow_t")], path)?;
            write_heart_rate(writer, path, "HeartRate", *value, true)?;
            return writer.end("Duration", path);
        }
        Duration::CaloriesBurned(value) => ("CaloriesBurned_t", "Calories", value.to_string()),
    };
    writer.start_attrs("Duration", &[("xsi:type", type_name)], path)?;
    writer.element(path, element, &value)?;
    writer.end("Duration", path)
}

fn write_target<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    target: &Target,
    path: &str,
) -> Result<(), WriteError> {
    match target {
        Target::None => {
            writer.start_attrs("Target", &[("xsi:type", "None_t")], path)?;
            writer.end("Target", path)
        }
        Target::Cadence(cadence) => {
            writer.start_attrs("Target", &[("xsi:type", "Cadence_t")], path)?;
            let low = required(&cadence.low, &field_path(path, "Low"))?;
            let high = required(&cadence.high, &field_path(path, "High"))?;
            writer.float(path, "Low", *low)?;
            writer.float(path, "High", *high)?;
            writer.end("Target", path)
        }
        Target::Speed(zone) => {
            writer.start_attrs("Target", &[("xsi:type", "Speed_t")], path)?;
            write_zone(writer, zone, &field_path(path, "SpeedZone"), "SpeedZone")?;
            writer.end("Target", path)
        }
        Target::HeartRate(zone) => {
            writer.start_attrs("Target", &[("xsi:type", "HeartRate_t")], path)?;
            write_zone(
                writer,
                zone,
                &field_path(path, "HeartRateZone"),
                "HeartRateZone",
            )?;
            writer.end("Target", path)
        }
    }
}

fn write_zone<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    zone: &Zone,
    path: &str,
    element: &str,
) -> Result<(), WriteError> {
    match zone {
        Zone::PredefinedSpeedZone(number) => {
            if *number == 0 || *number > 10 {
                return Err(WriteError::model(
                    field_path(path, "Number"),
                    "predefined speed zone must be between 1 and 10",
                ));
            }
            writer.start_attrs(element, &[("xsi:type", "PredefinedSpeedZone_t")], path)?;
            writer.element(path, "Number", &number.to_string())?;
        }
        Zone::CustomSpeedZone(zone) => {
            let view_as = required(&zone.view_as, &field_path(path, "ViewAs"))?;
            let low = required(
                &zone.low_in_meters_per_second,
                &field_path(path, "LowInMetersPerSecond"),
            )?;
            let high = required(
                &zone.high_in_meters_per_second,
                &field_path(path, "HighInMetersPerSecond"),
            )?;
            ensure_positive(&field_path(path, "LowInMetersPerSecond"), *low)?;
            ensure_positive(&field_path(path, "HighInMetersPerSecond"), *high)?;
            writer.start_attrs(element, &[("xsi:type", "CustomSpeedZone_t")], path)?;
            writer.element(path, "ViewAs", speed_type_name(view_as))?;
            writer.float(path, "LowInMetersPerSecond", *low)?;
            writer.float(path, "HighInMetersPerSecond", *high)?;
        }
        Zone::PredefinedHeartRateZone(number) => {
            if *number == 0 || *number > 5 {
                return Err(WriteError::model(
                    field_path(path, "Number"),
                    "predefined heart-rate zone must be between 1 and 5",
                ));
            }
            writer.start_attrs(element, &[("xsi:type", "PredefinedHeartRateZone_t")], path)?;
            writer.element(path, "Number", &number.to_string())?;
        }
        Zone::CustomHeartRateZone(zone) => {
            let low = required(&zone.low, &field_path(path, "Low"))?;
            let high = required(&zone.high, &field_path(path, "High"))?;
            writer.start_attrs(element, &[("xsi:type", "CustomHeartRateZone_t")], path)?;
            write_heart_rate(writer, path, "Low", *low, true)?;
            write_heart_rate(writer, path, "High", *high, true)?;
        }
    }
    writer.end(element, path)
}

fn ensure_positive(path: &str, value: f64) -> Result<(), WriteError> {
    ensure_finite(path, value)?;
    if value > 0.0 {
        Ok(())
    } else {
        Err(WriteError::model(path, "value must be greater than zero"))
    }
}

fn write_course_list<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    list: &CourseList,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Courses", path)?;
    if let Some(courses) = &list.cources {
        for (index, course) in courses.iter().enumerate() {
            write_course(
                writer,
                course,
                &indexed_path(&field_path(path, "Course"), index),
            )?;
        }
    }
    writer.end("Courses", path)
}

fn write_course<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    course: &Course,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&course.name, &field_path(path, "Name"))?;
    let name = validate_restricted_token(&field_path(path, "Name"), name, 15)?;
    writer.start("Course", path)?;
    writer.element(path, "Name", &name.emitted)?;
    if let Some(laps) = &course.laps {
        for (index, lap) in laps.iter().enumerate() {
            write_course_lap(writer, lap, &indexed_path(&field_path(path, "Lap"), index))?;
        }
    }
    if let Some(points) = &course.track_points {
        if !points.is_empty() {
            write_track(writer, points, &field_path(path, "Track"))?;
        }
    }
    writer.optional_string(path, "Notes", &course.notes)?;
    if let Some(point) = &course.course_point {
        write_course_point(writer, point, &field_path(path, "CoursePoint"))?;
    }
    if let Some(creator) = &course.creator {
        write_source(writer, creator, "Creator", &field_path(path, "Creator"))?;
    }
    writer.end("Course", path)
}

fn write_course_lap<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    lap: &CourseLap,
    path: &str,
) -> Result<(), WriteError> {
    let total_time = required(
        &lap.total_time_seconds,
        &field_path(path, "TotalTimeSeconds"),
    )?;
    let distance = required(&lap.distance_meters, &field_path(path, "DistanceMeters"))?;
    let intensity = required(&lap.intensity, &field_path(path, "Intensity"))?;
    ensure_finite(&field_path(path, "TotalTimeSeconds"), *total_time)?;
    ensure_finite(&field_path(path, "DistanceMeters"), *distance)?;
    writer.start("Lap", path)?;
    writer.float(path, "TotalTimeSeconds", *total_time)?;
    writer.float(path, "DistanceMeters", *distance)?;
    if let Some(position) = &lap.begin_position {
        write_position(
            writer,
            position,
            "BeginPosition",
            &field_path(path, "BeginPosition"),
        )?;
    }
    writer.optional_float(path, "BeginAltitudeMeters", &lap.begin_altitude_meters)?;
    if let Some(position) = &lap.end_position {
        write_position(
            writer,
            position,
            "EndPosition",
            &field_path(path, "EndPosition"),
        )?;
    }
    writer.optional_float(path, "EndAltitudeMeters", &lap.end_altitude_meters)?;
    if let Some(value) = lap.average_heart_rate_bpm {
        write_heart_rate(writer, path, "AverageHeartRateBpm", value, false)?;
    }
    if let Some(value) = lap.maximum_heart_rate_bpm {
        write_heart_rate(writer, path, "MaximumHeartRateBpm", value, false)?;
    }
    writer.element(path, "Intensity", intensity_name(intensity))?;
    if let Some(value) = lap.cadence {
        write_cadence(writer, path, "Cadence", value)?;
    }
    writer.end("Lap", path)
}

fn write_course_point<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    point: &CoursePoint,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&point.name, &field_path(path, "Name"))?;
    let name = validate_restricted_token(&field_path(path, "Name"), name, 10)?;
    let time = required(&point.time, &field_path(path, "Time"))?;
    let position = required(&point.position, &field_path(path, "Position"))?;
    let point_type = required(&point.point_type, &field_path(path, "PointType"))?;
    writer.start("CoursePoint", path)?;
    writer.element(path, "Name", &name.emitted)?;
    writer.element(
        path,
        "Time",
        &format_datetime(time, &field_path(path, "Time"))?,
    )?;
    write_position(writer, position, "Position", &field_path(path, "Position"))?;
    writer.optional_float(path, "AltitudeMeters", &point.altitude_meters)?;
    writer.element(path, "PointType", course_point_type_name(point_type))?;
    writer.optional_string(path, "Notes", &point.notes)?;
    writer.end("CoursePoint", path)
}

fn write_folders<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folders: &Folders,
    path: &str,
) -> Result<(), WriteError> {
    writer.start("Folders", path)?;
    if let Some(history) = &folders.history {
        write_history(writer, history, &field_path(path, "History"))?;
    }
    if let Some(workouts) = &folders.workouts {
        write_workout_folders(writer, workouts, &field_path(path, "Workouts"))?;
    }
    if let Some(courses) = &folders.courses {
        write_course_folders(writer, courses, &field_path(path, "Courses"))?;
    }
    writer.end("Folders", path)
}

fn write_history<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    history: &History,
    path: &str,
) -> Result<(), WriteError> {
    let running = required(&history.running, &field_path(path, "Running"))?;
    let biking = required(&history.biking, &field_path(path, "Biking"))?;
    let other = required(&history.other, &field_path(path, "Other"))?;
    let multi_sport = required(&history.multi_sport, &field_path(path, "MultiSport"))?;
    writer.start("History", path)?;
    write_history_folder(writer, running, "Running", &field_path(path, "Running"))?;
    write_history_folder(writer, biking, "Biking", &field_path(path, "Biking"))?;
    write_history_folder(writer, other, "Other", &field_path(path, "Other"))?;
    write_multi_sport_folder(
        writer,
        multi_sport,
        "MultiSport",
        &field_path(path, "MultiSport"),
    )?;
    writer.end("History", path)
}

fn write_history_folder<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folder: &HistoryFolder,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&folder.name, &field_path(path, "Name"))?;
    let name = LexicalValue::string(name, &field_path(path, "Name"))?;
    writer.start_attrs(element, &[("Name", &name.emitted)], path)?;
    if let Some(folders) = &folder.folders {
        for (index, child) in folders.iter().enumerate() {
            write_history_folder(
                writer,
                child,
                "Folder",
                &indexed_path(&field_path(path, "Folder"), index),
            )?;
        }
    }
    if let Some(refs) = &folder.activity_refs {
        for (index, id) in refs.iter().enumerate() {
            let ref_path = indexed_path(&field_path(path, "ActivityRef"), index);
            writer.start("ActivityRef", &ref_path)?;
            writer.element(
                &ref_path,
                "Id",
                &format_datetime(id, &field_path(&ref_path, "Id"))?,
            )?;
            writer.end("ActivityRef", &ref_path)?;
        }
    }
    if let Some(weeks) = &folder.weeks {
        for (index, week) in weeks.iter().enumerate() {
            write_week(
                writer,
                week,
                &indexed_path(&field_path(path, "Week"), index),
            )?;
        }
    }
    writer.optional_string(path, "Notes", &folder.notes)?;
    writer.end(element, path)
}

fn write_multi_sport_folder<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folder: &MultiSportFolder,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&folder.name, &field_path(path, "Name"))?;
    let name = LexicalValue::string(name, &field_path(path, "Name"))?;
    writer.start_attrs(element, &[("Name", &name.emitted)], path)?;
    if let Some(folders) = &folder.folders {
        for (index, child) in folders.iter().enumerate() {
            write_multi_sport_folder(
                writer,
                child,
                "Folder",
                &indexed_path(&field_path(path, "Folder"), index),
            )?;
        }
    }
    if let Some(refs) = &folder.multisport_activity_refs {
        for (index, id) in refs.iter().enumerate() {
            let ref_path = indexed_path(&field_path(path, "MultisportActivityRef"), index);
            writer.start("MultisportActivityRef", &ref_path)?;
            writer.element(
                &ref_path,
                "Id",
                &format_datetime(id, &field_path(&ref_path, "Id"))?,
            )?;
            writer.end("MultisportActivityRef", &ref_path)?;
        }
    }
    if let Some(weeks) = &folder.weeks {
        for (index, week) in weeks.iter().enumerate() {
            write_week(
                writer,
                week,
                &indexed_path(&field_path(path, "Week"), index),
            )?;
        }
    }
    writer.optional_string(path, "Notes", &folder.notes)?;
    writer.end(element, path)
}

fn write_week<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    week: &Week,
    path: &str,
) -> Result<(), WriteError> {
    let start_day = required(&week.start_day, &field_path(path, "StartDay"))?;
    writer.start_attrs(
        "Week",
        &[(
            "StartDay",
            &format_date(start_day, &field_path(path, "StartDay"))?,
        )],
        path,
    )?;
    writer.optional_string(path, "Notes", &week.notes)?;
    writer.end("Week", path)
}

fn write_workout_folders<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folders: &Workouts,
    path: &str,
) -> Result<(), WriteError> {
    let running = required(&folders.running, &field_path(path, "Running"))?;
    let biking = required(&folders.biking, &field_path(path, "Biking"))?;
    let other = required(&folders.other, &field_path(path, "Other"))?;
    writer.start("Workouts", path)?;
    write_workout_folder(writer, running, "Running", &field_path(path, "Running"))?;
    write_workout_folder(writer, biking, "Biking", &field_path(path, "Biking"))?;
    write_workout_folder(writer, other, "Other", &field_path(path, "Other"))?;
    writer.end("Workouts", path)
}

fn write_workout_folder<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folder: &WorkoutFolder,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&folder.name, &field_path(path, "Name"))?;
    let name = LexicalValue::string(name, &field_path(path, "Name"))?;
    writer.start_attrs(element, &[("Name", &name.emitted)], path)?;
    if let Some(folders) = &folder.folders {
        for (index, child) in folders.iter().enumerate() {
            write_workout_folder(
                writer,
                child,
                "Folder",
                &indexed_path(&field_path(path, "Folder"), index),
            )?;
        }
    }
    if let Some(refs) = &folder.workout_name_refs {
        for (index, id) in refs.iter().enumerate() {
            let ref_path = indexed_path(&field_path(path, "WorkoutNameRef"), index);
            let id = validate_restricted_token(&field_path(&ref_path, "Id"), id, 15)?;
            writer.start("WorkoutNameRef", &ref_path)?;
            writer.element(&ref_path, "Id", &id.emitted)?;
            writer.end("WorkoutNameRef", &ref_path)?;
        }
    }
    writer.end(element, path)
}

fn write_course_folders<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folders: &Courses,
    path: &str,
) -> Result<(), WriteError> {
    let course_folder = required(&folders.course_folder, &field_path(path, "CourseFolder"))?;
    writer.start("Courses", path)?;
    write_course_folder(
        writer,
        course_folder,
        "CourseFolder",
        &field_path(path, "CourseFolder"),
    )?;
    writer.end("Courses", path)
}

fn write_course_folder<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    folder: &CourseFolder,
    element: &str,
    path: &str,
) -> Result<(), WriteError> {
    let name = required(&folder.name, &field_path(path, "Name"))?;
    let name = LexicalValue::string(name, &field_path(path, "Name"))?;
    writer.start_attrs(element, &[("Name", &name.emitted)], path)?;
    if let Some(folders) = &folder.folders {
        for (index, child) in folders.iter().enumerate() {
            write_course_folder(
                writer,
                child,
                "Folder",
                &indexed_path(&field_path(path, "Folder"), index),
            )?;
        }
    }
    if let Some(refs) = &folder.course_name_refs {
        for (index, id) in refs.iter().enumerate() {
            let ref_path = indexed_path(&field_path(path, "CourseNameRef"), index);
            let id = validate_restricted_token(&field_path(&ref_path, "Id"), id, 15)?;
            writer.start("CourseNameRef", &ref_path)?;
            writer.element(&ref_path, "Id", &id.emitted)?;
            writer.end("CourseNameRef", &ref_path)?;
        }
    }
    writer.optional_string(path, "Notes", &folder.notes)?;
    writer.end(element, path)
}

fn write_multi_sport_session<W: IoWrite>(
    writer: &mut StreamWriter<W>,
    session: &MultiSportSession,
    path: &str,
) -> Result<(), WriteError> {
    let id = required(&session.id, &field_path(path, "Id"))?;
    let sports = required(&session.sports, &field_path(path, "sports"))?;
    if sports.is_empty() {
        return Err(WriteError::model(
            field_path(path, "FirstSport"),
            "a multi-sport session requires a first activity",
        ));
    }
    if sports[0].transition.is_some() {
        return Err(WriteError::model(
            field_path(path, "FirstSport.Transition"),
            "FirstSport cannot contain a transition in this model",
        ));
    }
    required(
        &sports[0].activity,
        &field_path(path, "FirstSport.Activity"),
    )?;
    writer.start("MultiSportSession", path)?;
    writer.element(path, "Id", &format_datetime(id, &field_path(path, "Id"))?)?;
    writer.start("FirstSport", &field_path(path, "FirstSport"))?;
    write_activity(
        writer,
        required(
            &sports[0].activity,
            &field_path(path, "FirstSport.Activity"),
        )?,
        &field_path(path, "FirstSport.Activity"),
    )?;
    writer.end("FirstSport", &field_path(path, "FirstSport"))?;
    for (index, sport) in sports.iter().enumerate().skip(1) {
        let sport_path = indexed_path(&field_path(path, "NextSport"), index - 1);
        writer.start("NextSport", &sport_path)?;
        if let Some(transition) = &sport.transition {
            write_activity_lap(
                writer,
                transition,
                "Transition",
                &field_path(&sport_path, "Transition"),
            )?;
        }
        write_activity(
            writer,
            required(&sport.activity, &field_path(&sport_path, "Activity"))?,
            &field_path(&sport_path, "Activity"),
        )?;
        writer.end("NextSport", &sport_path)?;
    }
    writer.optional_string(path, "Notes", &session.notes)?;
    writer.end("MultiSportSession", path)
}
