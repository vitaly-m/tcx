# TCX

The Rust library to interact with XML files in TCX format. The implementation is based on
[TrainingCenterDatabasev2](https://www8.garmin.com/xmlschemas/TrainingCenterDatabasev2.xsd) and
[ActivityExtensionv2](https://www8.garmin.com/xmlschemas/ActivityExtensionv2.xsd) schemas.

## Supported high-level types

Types mentioned below are supported with all required subtypes for them:

* ActivityList_t and all required types
* AbstractSource_t
    * Device_t
    * Application_t
* Workouts, Courses, Folders, and MultiSportSession values representable by the public model
* Extensions:
    * ActivityTrackpointExtension_t (TPX)
    * ActivityLapExtension_t (LX)

## Streaming writer

`quick_tcx::write` serializes a borrowed `TrainingCenterDatabase` directly to any
`std::io::Write` destination. It emits XML incrementally and returns a structured
`WriteError`; model errors include the field path, and destination I/O errors retain
their source error.

```rust
let db = quick_tcx::TrainingCenterDatabase {
    folders: None,
    activity_list: None,
    workout_list: None,
    course_list: None,
    author: None,
};
let mut xml = Vec::new();
quick_tcx::write(&db, &mut xml)?;
# Ok::<(), quick_tcx::WriteError>(())
```

The writer covers all values representable by the existing public model, including
TPX/LX extensions and XSD enum spellings. It validates required values, rejects
non-finite floats, escapes text and attributes, preserves fractional seconds in
`dateTime` values, and checks XSD key/keyref/unique relationships at document level.

### Schema-aware lexical values

For `xsd:string` attributes, including folder `Name` attributes, tab, LF, and CR
are emitted as `&#x9;`, `&#xA;`, and `&#xD;`; XML metacharacters are escaped once.
The parsed value therefore remains exactly the model value, and document identity
uses that same value. Text nodes use `&#xD;` for carriage returns so XML line-end
normalization cannot change them. XML-1.0-forbidden characters return a contextual
`WriteError::Model` instead of producing invalid XML. XSD `date`/`dateTime`
values reject year `0000` with a field-path error; expanded positive years are
emitted without a leading `+`, and negative years use the XSD lexical form.

For `Token_t`-derived values, XML Schema `whiteSpace="collapse"` is applied once.
Validation, key/keyref identity, and emission all use the collapsed value; this
includes workout/course/step/plan/course-point names, source names, build
`Time`/`Builder`, `LangID`, `PartNumber`, and name references. Raw Token_t lexical
whitespace is not preserved, and this normalization is part of the `full_model`
write-coverage boundary rather than a universal round-trip guarantee. Empty and
XML-whitespace-only `Token_t` values, including `AbstractSource_t.Name`, collapse
to an empty string and are emitted as empty elements rather than rejected as
missing required text.

### `full_model` and round-trip boundary

`full_model` means **write coverage for every value representable by the public
model**, not a universal `read(write(db))` equality guarantee. The existing reader
still handles only its original activity/author subset. Workouts, Courses, Folders,
MultiSportSession, arbitrary XSD extensions, and reader/model gaps are not promised
to round-trip. In particular, the reader does not currently handle every optional
source field emitted by the writer (for example `Build.Builder`).

The model cannot represent every XSD construct. Multiple tracks are flattened into
one track for the model's trackpoint vector, only one course point can be stored,
and distinct FirstSport/NextSport values are not independently representable. The
writer maps the first multi-sport activity to FirstSport and subsequent activities
to NextSport, and returns a contextual error for an unrepresentable FirstSport
transition instead of dropping it. `ScheduledOn` and `Week.StartDay` use the XSD
`date` representation (calendar date only).

## Local and release usage

For a local checkout, use a path dependency:

```toml
[dependencies]
quick_tcx = { path = "../tcx" }
```

For the published crate release, consumers use:

```toml
[dependencies]
quick_tcx = "0.2.0"
```

The application dependency update is a separate owner-approved follow-up.

## Verification boundary

Structural tests and official-XSD validation of the synthetic full-model document are
not a substitute for real Garmin reference fixtures or a Garmin importer. Those
inputs, application manual/REST/Polar import checks, and an owner-approved numeric
write-performance target remain explicit pending gates unless separately recorded.
