use chrono::{DateTime, TimeZone, Timelike, Utc};
use quick_tcx::*;
use quick_xml::events::Event;
use quick_xml::Reader;

fn datetime(second: u32) -> DateTime<Utc> {
    Utc.timestamp_opt(1_600_000_000 + i64::from(second), 123_456_789)
        .unwrap()
}

fn datetime_at_year(year: i32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, 1, 2, 3, 4, 5).unwrap()
}

fn version() -> Version {
    Version {
        version_major: 1,
        version_minor: 2,
        build_major: Some(3),
        build_minor: Some(4),
    }
}

fn application(build_type: BuildType) -> Application {
    Application {
        name: "Unicode & <Application> \"quoted\"".to_string(),
        build: Build {
            version: version(),
            build_type: Some(build_type),
            time: Some("build & time".to_string()),
            builder: Some("builder".to_string()),
        },
        lang_id: "EN".to_string(),
        part_number: "ABC-12345-ZZ".to_string(),
    }
}

fn device() -> Device {
    Device {
        name: "Device & one".to_string(),
        unit_id: 42,
        product_id: 43,
        version: version(),
    }
}

fn position() -> Position {
    Position {
        latitude_degrees: 51.5,
        longitude_degrees: 39.25,
    }
}

fn track_point(second: u32) -> TrackPoint {
    TrackPoint {
        time: datetime(second),
        position: Some(position()),
        altitude_meters: Some(100.25),
        distance_meters: Some(10.5),
        heart_rate_bpm: Some(120),
        cadence: Some(90),
        sensor_state: Some(SensorState::Present),
        extension: Some(ActivityTrackPointExtension {
            speed: Some(2.5),
            run_cadence: Some(80),
            watts: Some(200),
            cadence_sensor: Some(CadenceSensorType::Bike),
        }),
    }
}

fn activity_lap(second: u32) -> ActivityLap {
    ActivityLap {
        total_time_seconds: 60.5,
        distance_meters: 1000.25,
        maximum_speed: Some(4.5),
        calories: 500,
        average_heart_rate_bpm: Some(130),
        maximum_heart_rate_bpm: Some(160),
        intensity: Intensity::Active,
        cadence: Some(90),
        trigger_method: TriggerMethod::Manual,
        track_points: vec![track_point(second)],
        notes: Some("lap & notes".to_string()),
        start_time: datetime(second),
        extension: Some(ActivityLapExtension {
            avg_speed: Some(3.5),
            max_bike_cadence: Some(100),
            avg_run_cadence: Some(80),
            max_run_cadence: Some(90),
            steps: Some(10),
            avg_watts: Some(150),
            max_watts: Some(250),
        }),
    }
}

fn activity(sport: Sport, second: u32) -> Activity {
    Activity {
        id: datetime(second),
        laps: vec![activity_lap(second + 1)],
        notes: Some("activity & notes".to_string()),
        training: Some(Training {
            quick_workout_results: Some(QuickWorkout {
                total_time_seconds: 60.5,
                distance_meters: 1000.25,
            }),
            plan: Some(Plan {
                name: Some("Plan".to_string()),
                training_type: TrainingType::Workout,
                interval_workout: true,
            }),
            virtual_partner: true,
        }),
        creator: Some(SourceType::Device(device())),
        sport,
    }
}

fn course_lap() -> CourseLap {
    CourseLap {
        total_time_seconds: Some(60.5),
        distance_meters: Some(1000.25),
        begin_position: Some(position()),
        begin_altitude_meters: Some(10.5),
        end_position: Some(position()),
        end_altitude_meters: Some(20.5),
        average_heart_rate_bpm: Some(120),
        maximum_heart_rate_bpm: Some(150),
        intensity: Some(Intensity::Resting),
        cadence: Some(90),
    }
}

fn course_point(point_type: CoursePointType) -> CoursePoint {
    CoursePoint {
        name: Some("Point".to_string()),
        time: Some(datetime(200)),
        position: Some(position()),
        altitude_meters: Some(30.5),
        point_type: Some(point_type),
        notes: Some("point notes".to_string()),
    }
}

fn step(step_id: u8, duration: Duration, target: Target) -> StepType {
    StepType::Step(Step {
        step_id: Some(step_id),
        name: Some("Step".to_string()),
        duration: Some(duration),
        intensity: Some(Intensity::Active),
        target: Some(target),
    })
}

fn workout() -> Workout {
    let steps = vec![
        step(1, Duration::Time(60), Target::None),
        step(
            2,
            Duration::Distance(1000),
            Target::Cadence(Cadence {
                low: Some(60.0),
                high: Some(90.0),
            }),
        ),
        step(
            3,
            Duration::HeartRateAbove(120),
            Target::Speed(Zone::PredefinedSpeedZone(2)),
        ),
        step(
            4,
            Duration::HeartRateBelow(150),
            Target::Speed(Zone::CustomSpeedZone(CustomSpeedZone {
                view_as: Some(SpeedType::Pace),
                low_in_meters_per_second: Some(1.0),
                high_in_meters_per_second: Some(2.0),
            })),
        ),
        step(
            5,
            Duration::CaloriesBurned(500),
            Target::HeartRate(Zone::PredefinedHeartRateZone(3)),
        ),
        StepType::Repeat(Repeat {
            step_id: Some(6),
            repetitions: Some(2),
            children: Some(vec![
                step(
                    7,
                    Duration::Time(30),
                    Target::HeartRate(Zone::CustomHeartRateZone(CustomHeartRateZone {
                        low: Some(100),
                        high: Some(140),
                    })),
                ),
                step(8, Duration::Distance(500), Target::None),
            ]),
        }),
        step(
            9,
            Duration::Time(30),
            Target::Speed(Zone::CustomSpeedZone(CustomSpeedZone {
                view_as: Some(SpeedType::Speed),
                low_in_meters_per_second: Some(2.0),
                high_in_meters_per_second: Some(3.0),
            })),
        ),
    ];
    Workout {
        name: Some("Workout".to_string()),
        steps: Some(steps),
        scheduled_on: Some(datetime(300)),
        notes: Some("workout notes".to_string()),
        creator: Some(SourceType::Application(application(BuildType::Alpha))),
        sport: Some(Sport::Running),
    }
}

fn history_folder(name: &str, activity_id: DateTime<Utc>) -> HistoryFolder {
    HistoryFolder {
        folders: Some(vec![HistoryFolder {
            folders: None,
            activity_refs: Some(vec![activity_id]),
            weeks: Some(vec![Week {
                notes: Some("child week".to_string()),
                start_day: Some(datetime(400)),
            }]),
            notes: Some("child notes".to_string()),
            name: Some("child".to_string()),
        }]),
        activity_refs: Some(vec![activity_id, activity_id]),
        weeks: Some(vec![Week {
            notes: Some("week notes".to_string()),
            start_day: Some(datetime(401)),
        }]),
        notes: Some("history notes".to_string()),
        name: Some(name.to_string()),
    }
}

fn multi_sport_folder(name: &str, session_id: DateTime<Utc>) -> MultiSportFolder {
    MultiSportFolder {
        folders: Some(vec![MultiSportFolder {
            folders: None,
            multisport_activity_refs: Some(vec![session_id]),
            weeks: None,
            notes: None,
            name: Some("child multi".to_string()),
        }]),
        multisport_activity_refs: Some(vec![session_id, session_id]),
        weeks: Some(vec![Week {
            notes: Some("multi week".to_string()),
            start_day: Some(datetime(402)),
        }]),
        notes: Some("multi notes".to_string()),
        name: Some(name.to_string()),
    }
}

fn workout_folder(name: &str) -> WorkoutFolder {
    WorkoutFolder {
        folders: Some(vec![WorkoutFolder {
            folders: None,
            workout_name_refs: Some(vec!["Workout".to_string()]),
            name: Some("child workout folder".to_string()),
        }]),
        workout_name_refs: Some(vec!["Workout".to_string(), "Workout".to_string()]),
        name: Some(name.to_string()),
    }
}

fn course_folder(name: &str) -> CourseFolder {
    CourseFolder {
        folders: Some(vec![CourseFolder {
            folders: None,
            course_name_refs: Some(vec!["C0".to_string()]),
            notes: None,
            name: Some("child course folder".to_string()),
        }]),
        course_name_refs: Some(vec!["C0".to_string(), "C0".to_string()]),
        notes: Some("course folder notes".to_string()),
        name: Some(name.to_string()),
    }
}

fn full_model() -> TrainingCenterDatabase {
    let mut activities = vec![
        activity(Sport::Running, 1),
        activity(Sport::Biking, 11),
        activity(Sport::Other, 21),
        activity(Sport::Running, 31),
        activity(Sport::Biking, 41),
    ];
    for (index, activity) in activities.iter_mut().enumerate() {
        activity.laps[0].trigger_method = match index {
            0 => TriggerMethod::Manual,
            1 => TriggerMethod::Distance,
            2 => TriggerMethod::Location,
            3 => TriggerMethod::Time,
            _ => TriggerMethod::HeartRate,
        };
        activity.laps[0].intensity = if index % 2 == 0 {
            Intensity::Active
        } else {
            Intensity::Resting
        };
        activity.laps[0].track_points[0].sensor_state = Some(if index % 2 == 0 {
            SensorState::Present
        } else {
            SensorState::Absent
        });
        activity.laps[0].track_points[0]
            .extension
            .as_mut()
            .unwrap()
            .cadence_sensor = Some(if index % 2 == 0 {
            CadenceSensorType::Footpod
        } else {
            CadenceSensorType::Bike
        });
        if index == 1 {
            activity
                .training
                .as_mut()
                .unwrap()
                .plan
                .as_mut()
                .unwrap()
                .training_type = TrainingType::Course;
        }
        activity.creator = Some(if index == 0 {
            SourceType::Device(device())
        } else {
            SourceType::Application(application(match index {
                1 => BuildType::Internal,
                2 => BuildType::Alpha,
                3 => BuildType::Beta,
                _ => BuildType::Release,
            }))
        });
    }
    let session = MultiSportSession {
        id: Some(datetime(101)),
        sports: Some(vec![
            MultiActivity {
                transition: None,
                activity: Some(activity(Sport::Running, 101)),
            },
            MultiActivity {
                transition: Some(activity_lap(111)),
                activity: Some(activity(Sport::Biking, 111)),
            },
        ]),
        notes: Some("multi session notes".to_string()),
    };
    let point_types = vec![
        CoursePointType::Generic,
        CoursePointType::Summit,
        CoursePointType::Valley,
        CoursePointType::Water,
        CoursePointType::Food,
        CoursePointType::Danger,
        CoursePointType::Left,
        CoursePointType::Right,
        CoursePointType::Straight,
        CoursePointType::FirstAid,
        CoursePointType::Category4,
        CoursePointType::Category3,
        CoursePointType::Category2,
        CoursePointType::Category1,
        CoursePointType::HorsCategory,
        CoursePointType::Sprint,
    ];
    let courses = point_types
        .into_iter()
        .enumerate()
        .map(|(index, point_type)| Course {
            name: Some(format!("C{}", index)),
            laps: Some(vec![course_lap()]),
            track_points: Some(vec![track_point(500 + index as u32)]),
            notes: Some("course notes".to_string()),
            course_point: Some(course_point(point_type)),
            creator: Some(SourceType::Device(device())),
        })
        .collect();
    TrainingCenterDatabase {
        folders: Some(Folders {
            history: Some(History {
                running: Some(history_folder("running", datetime(1))),
                biking: Some(history_folder("biking", datetime(1))),
                other: Some(history_folder("other", datetime(1))),
                multi_sport: Some(multi_sport_folder("multi", datetime(101))),
            }),
            workouts: Some(Workouts {
                running: Some(workout_folder("running")),
                biking: Some(workout_folder("biking")),
                other: Some(workout_folder("other")),
            }),
            courses: Some(Courses {
                course_folder: Some(course_folder("root")),
            }),
        }),
        activity_list: Some(ActivityList {
            activities,
            multi_sport_sessions: vec![session],
        }),
        workout_list: Some(WorkoutList {
            workouts: Some(vec![workout()]),
        }),
        course_list: Some(CourseList {
            cources: Some(courses),
        }),
        author: Some(SourceType::Application(application(BuildType::Release))),
    }
}

fn single_activity_db(id: DateTime<Utc>) -> TrainingCenterDatabase {
    let mut activity = activity(Sport::Running, 1);
    activity.id = id;
    TrainingCenterDatabase {
        folders: None,
        activity_list: Some(ActivityList {
            activities: vec![activity],
            multi_sport_sessions: Vec::new(),
        }),
        workout_list: None,
        course_list: None,
        author: None,
    }
}

fn assert_year_zero_activity_error(expected_path: &str, mutate: impl FnOnce(&mut Activity)) {
    let mut db = single_activity_db(datetime(1));
    mutate(&mut db.activity_list.as_mut().unwrap().activities[0]);
    assert_model_error(&db, expected_path);
}

fn assert_year_zero_model_error(
    expected_path: &str,
    mutate: impl FnOnce(&mut TrainingCenterDatabase),
) {
    let mut db = full_model();
    mutate(&mut db);
    assert_model_error(&db, expected_path);
}

#[test]
fn xsd_year_zero_is_rejected_with_field_context() {
    assert_year_zero_activity_error("Activity[0].Id", |activity| {
        activity.id = datetime_at_year(0);
    });
    assert_year_zero_activity_error("Lap[0].StartTime", |activity| {
        activity.laps[0].start_time = datetime_at_year(0);
    });
    assert_year_zero_activity_error("Trackpoint[0].Time", |activity| {
        activity.laps[0].track_points[0].time = datetime_at_year(0);
    });
    assert_year_zero_model_error("ScheduledOn", |db| {
        db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0].scheduled_on =
            Some(datetime_at_year(0));
    });
    assert_year_zero_model_error("CoursePoint.Time", |db| {
        db.course_list.as_mut().unwrap().cources.as_mut().unwrap()[0]
            .course_point
            .as_mut()
            .unwrap()
            .time = Some(datetime_at_year(0));
    });
    assert_year_zero_model_error("ActivityRef", |db| {
        db.folders
            .as_mut()
            .unwrap()
            .history
            .as_mut()
            .unwrap()
            .running
            .as_mut()
            .unwrap()
            .activity_refs
            .as_mut()
            .unwrap()[0] = datetime_at_year(0);
    });
    assert_year_zero_model_error("MultisportActivityRef", |db| {
        db.folders
            .as_mut()
            .unwrap()
            .history
            .as_mut()
            .unwrap()
            .multi_sport
            .as_mut()
            .unwrap()
            .multisport_activity_refs
            .as_mut()
            .unwrap()[0] = datetime_at_year(0);
    });
    assert_year_zero_model_error("MultiSportSession[0].Id", |db| {
        db.activity_list.as_mut().unwrap().multi_sport_sessions[0].id = Some(datetime_at_year(0));
    });
    assert_year_zero_model_error("StartDay", |db| {
        db.folders
            .as_mut()
            .unwrap()
            .history
            .as_mut()
            .unwrap()
            .running
            .as_mut()
            .unwrap()
            .weeks
            .as_mut()
            .unwrap()[0]
            .start_day = Some(datetime_at_year(0));
    });
}

#[test]
fn xsd_expanded_year_is_emitted_without_plus() {
    let xml = write_xml(&single_activity_db(datetime_at_year(10_000)));
    assert!(xml.contains("<Id>10000-01-02T03:04:05Z</Id>"), "{}", xml);
    assert!(!xml.contains("+10000"), "{}", xml);

    let mut db = full_model();
    db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0].scheduled_on =
        Some(datetime_at_year(10_000));
    db.folders
        .as_mut()
        .unwrap()
        .history
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .weeks
        .as_mut()
        .unwrap()[0]
        .start_day = Some(datetime_at_year(10_000));
    let xml = write_xml(&db);
    assert!(
        xml.contains("<ScheduledOn>10000-01-02</ScheduledOn>"),
        "{}",
        xml
    );
    assert!(xml.contains("StartDay=\"10000-01-02\""), "{}", xml);
    assert!(!xml.contains("+10000"), "{}", xml);
}

#[test]
fn xsd_negative_year_uses_xsd_lexical_form() {
    let xml = write_xml(&single_activity_db(datetime_at_year(-1)));
    assert!(xml.contains("<Id>-0001-01-02T03:04:05Z</Id>"), "{}", xml);
    assert!(!xml.contains("+"), "{}", xml);
}

fn write_xml(db: &TrainingCenterDatabase) -> String {
    let mut bytes = Vec::new();
    write(db, &mut bytes).unwrap();
    String::from_utf8(bytes).unwrap()
}

fn assert_well_formed(xml: &str) {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("invalid XML: {}", error),
        }
        buffer.clear();
    }
}

fn name_attributes(xml: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut values = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(start)) => {
                for attribute in start.attributes() {
                    let attribute = attribute.unwrap();
                    if attribute.key.as_ref() == b"Name" {
                        values.push(attribute.unescape_value().unwrap().into_owned());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("invalid XML: {}", error),
        }
        buffer.clear();
    }
    values
}

fn text_values(xml: &str, element: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut buffer = Vec::new();
    let mut stack = Vec::new();
    let mut values = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(start)) => {
                stack.push(String::from_utf8(start.name().as_ref().to_vec()).unwrap());
            }
            Ok(Event::End(_)) => {
                stack.pop();
            }
            Ok(Event::Text(text)) => {
                if stack.last().map(String::as_str) == Some(element) {
                    values.push(text.unescape().unwrap().into_owned());
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => panic!("invalid XML: {}", error),
        }
        buffer.clear();
    }
    values
}

#[test]
fn empty_database_is_a_complete_namespaced_document() {
    let db = TrainingCenterDatabase {
        folders: None,
        activity_list: None,
        workout_list: None,
        course_list: None,
        author: None,
    };
    let xml = write_xml(&db);
    assert_well_formed(&xml);
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("xmlns=\"http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2\""));
    assert!(xml.contains("xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""));
    assert!(xml.ends_with("</TrainingCenterDatabase>"));
}

#[test]
fn existing_activity_and_author_fixtures_round_trip() {
    for bytes in [
        &include_bytes!("../test_resources/test.tcx.xml")[..],
        &include_bytes!("../test_resources/biking.tcx.xml")[..],
    ] {
        let original = read(bytes).unwrap();
        let mut encoded = Vec::new();
        write(&original, &mut encoded).unwrap();
        let decoded = read(encoded.as_slice()).unwrap();
        assert_eq!(original, decoded);
    }
}

#[test]
fn full_model_structural_coverage() {
    let xml = write_xml(&full_model());
    assert_well_formed(&xml);

    // Root and nested section ordering follows the TCX XSD sequences.
    let folders = xml.find("<Folders>").unwrap();
    let activities = xml.find("<Activities>").unwrap();
    let workouts = xml.rfind("<Workouts>").unwrap();
    let courses = xml.rfind("<Courses>").unwrap();
    let author = xml.find("<Author").unwrap();
    assert!(
        folders < activities && activities < workouts && workouts < courses && courses < author
    );

    let expected = [
        // Folders, references, weeks, and recursive folders.
        "<History>",
        "<MultiSport Name=\"multi\">",
        "<ActivityRef>",
        "<MultisportActivityRef>",
        "<Week StartDay=\"2020-09-13\">",
        "<WorkoutNameRef>",
        "<CourseNameRef>",
        "<CourseFolder Name=\"root\">",
        // Activities, training, sources, and all supported enum spellings.
        "<Activity Sport=\"Running\">",
        "<Activity Sport=\"Biking\">",
        "<Activity Sport=\"Other\">",
        "<Training VirtualPartner=\"true\">",
        "<QuickWorkoutResults>",
        "<Plan Type=\"Workout\" IntervalWorkout=\"true\">",
        "<Plan Type=\"Course\" IntervalWorkout=\"true\">",
        "xsi:type=\"Device_t\"",
        "xsi:type=\"Application_t\"",
        "<Type>Internal</Type>",
        "<Type>Alpha</Type>",
        "<Type>Beta</Type>",
        "<Type>Release</Type>",
        "<Builder>builder</Builder>",
        "<TriggerMethod>Manual</TriggerMethod>",
        "<TriggerMethod>Distance</TriggerMethod>",
        "<TriggerMethod>Location</TriggerMethod>",
        "<TriggerMethod>Time</TriggerMethod>",
        "<TriggerMethod>HeartRate</TriggerMethod>",
        "<Intensity>Active</Intensity>",
        "<Intensity>Resting</Intensity>",
        "<SensorState>Present</SensorState>",
        "<SensorState>Absent</SensorState>",
        // LX and TPX extension values and attributes.
        "<LX xmlns=\"http://www.garmin.com/xmlschemas/ActivityExtension/v2\">",
        "<AvgSpeed>3.5</AvgSpeed>",
        "<MaxBikeCadence>100</MaxBikeCadence>",
        "<AvgRunCadence>80</AvgRunCadence>",
        "<MaxRunCadence>90</MaxRunCadence>",
        "<Steps>10</Steps>",
        "<AvgWatts>150</AvgWatts>",
        "<MaxWatts>250</MaxWatts>",
        "<TPX xmlns=\"http://www.garmin.com/xmlschemas/ActivityExtension/v2\" CadenceSensor=\"Footpod\">",
        "<TPX xmlns=\"http://www.garmin.com/xmlschemas/ActivityExtension/v2\" CadenceSensor=\"Bike\">",
        "<Speed>2.5</Speed>",
        "<RunCadence>80</RunCadence>",
        "<Watts>200</Watts>",
        // Workout steps, abstract XSD types, durations, targets, and zones.
        "<Step xsi:type=\"Step_t\">",
        "<Step xsi:type=\"Repeat_t\">",
        "<Child xsi:type=\"Step_t\">",
        "<Duration xsi:type=\"Time_t\">",
        "<Duration xsi:type=\"Distance_t\">",
        "<Duration xsi:type=\"HeartRateAbove_t\">",
        "<Duration xsi:type=\"HeartRateBelow_t\">",
        "<Duration xsi:type=\"CaloriesBurned_t\">",
        "<Target xsi:type=\"None_t\">",
        "<Target xsi:type=\"Cadence_t\">",
        "<Target xsi:type=\"Speed_t\">",
        "<Target xsi:type=\"HeartRate_t\">",
        "xsi:type=\"PredefinedSpeedZone_t\"",
        "xsi:type=\"CustomSpeedZone_t\"",
        "xsi:type=\"PredefinedHeartRateZone_t\"",
        "xsi:type=\"CustomHeartRateZone_t\"",
        "<ViewAs>Pace</ViewAs>",
        "<ViewAs>Speed</ViewAs>",
        "<Low xsi:type=\"HeartRateInBeatsPerMinute_t\">",
        "<High xsi:type=\"HeartRateInBeatsPerMinute_t\">",
        // Course values and every CoursePointType XSD spelling.
        "<BeginPosition>",
        "<EndPosition>",
        "<CoursePoint>",
        "<PointType>Generic</PointType>",
        "<PointType>Summit</PointType>",
        "<PointType>Valley</PointType>",
        "<PointType>Water</PointType>",
        "<PointType>Food</PointType>",
        "<PointType>Danger</PointType>",
        "<PointType>Left</PointType>",
        "<PointType>Right</PointType>",
        "<PointType>Straight</PointType>",
        "<PointType>First Aid</PointType>",
        "<PointType>4th Category</PointType>",
        "<PointType>3rd Category</PointType>",
        "<PointType>2nd Category</PointType>",
        "<PointType>1st Category</PointType>",
        "<PointType>Hors Category</PointType>",
        "<PointType>Sprint</PointType>",
        // MultiSport FirstSport/NextSport mapping.
        "<FirstSport>",
        "<NextSport>",
        "<Transition StartTime=",
    ];
    for value in expected {
        assert!(xml.contains(value), "missing XML mapping: {}", value);
    }
}

#[test]
fn missing_required_workout_value_has_field_context() {
    let mut db = TrainingCenterDatabase {
        folders: None,
        activity_list: None,
        workout_list: Some(WorkoutList {
            workouts: Some(vec![Workout {
                name: None,
                steps: Some(vec![step(1, Duration::Time(1), Target::None)]),
                scheduled_on: None,
                notes: None,
                creator: None,
                sport: Some(Sport::Running),
            }]),
        }),
        course_list: None,
        author: None,
    };
    let error = write(&db, &mut Vec::new()).unwrap_err();
    assert!(matches!(error, WriteError::Model { .. }));
    assert!(error.path().contains("Workout[0].Name"), "{}", error);
    db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0].name =
        Some("Valid".to_string());
}

#[test]
fn non_finite_numbers_are_rejected_with_the_field_path() {
    let mut db = TrainingCenterDatabase {
        folders: None,
        activity_list: Some(ActivityList {
            activities: vec![activity(Sport::Running, 1)],
            multi_sport_sessions: Vec::new(),
        }),
        workout_list: None,
        course_list: None,
        author: None,
    };
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        db.activity_list.as_mut().unwrap().activities[0].laps[0].total_time_seconds = value;
        let error = write(&db, &mut Vec::new()).unwrap_err();
        assert!(matches!(error, WriteError::Model { .. }));
        assert!(error.path().ends_with("TotalTimeSeconds"), "{}", error);
        assert!(error.to_string().contains("finite"), "{}", error);
    }
}

struct FailingWriter;

impl std::io::Write for FailingWriter {
    fn write(&mut self, _buffer: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("destination failed"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn destination_io_errors_are_preserved() {
    let db = TrainingCenterDatabase {
        folders: None,
        activity_list: None,
        workout_list: None,
        course_list: None,
        author: None,
    };
    let error = write(&db, &mut FailingWriter).unwrap_err();
    match error {
        WriteError::Io { source, .. } => {
            assert_eq!(source.kind(), std::io::ErrorKind::Other);
            assert_eq!(source.to_string(), "destination failed");
        }
        other => panic!("expected I/O error, got {:?}", other),
    }
}

#[test]
fn escaping_and_fractional_timestamps_survive_the_reader() {
    let special = "Unicode привет & <tag> \"quote\" 'apostrophe'";
    let mut activity = activity(Sport::Running, 1);
    activity.notes = Some(special.to_string());
    activity.id = Utc.timestamp_opt(1_600_000_000, 123_456_789).unwrap();
    activity.laps[0].start_time = activity.id;
    activity.laps[0].track_points[0].time = activity.id;
    let db = TrainingCenterDatabase {
        folders: None,
        activity_list: Some(ActivityList {
            activities: vec![activity],
            multi_sport_sessions: Vec::new(),
        }),
        workout_list: None,
        course_list: None,
        author: None,
    };
    let xml = write_xml(&db);
    assert!(xml.contains("Unicode привет &amp; &lt;tag&gt;"));
    assert!(xml.contains("2020-09-13T12:26:40.123456789Z"));
    let decoded = read(xml.as_bytes()).unwrap();
    let decoded_activity = &decoded.activity_list.unwrap().activities[0];
    assert_eq!(decoded_activity.notes.as_deref(), Some(special));
    assert_eq!(decoded_activity.id.nanosecond(), 123_456_789);
}

#[test]
fn attributes_are_escaped_and_empty_activity_is_rejected() {
    let mut folder = workout_folder("running");
    folder.name = Some("A & \"quoted\" <folder>".to_string());
    let db = TrainingCenterDatabase {
        folders: Some(Folders {
            history: None,
            workouts: Some(Workouts {
                running: Some(folder),
                biking: Some(workout_folder("biking")),
                other: Some(workout_folder("other")),
            }),
            courses: None,
        }),
        activity_list: None,
        workout_list: Some(WorkoutList {
            workouts: Some(vec![workout()]),
        }),
        course_list: None,
        author: None,
    };
    let xml = write_xml(&db);
    assert!(xml.contains("Name=\"A &amp; &quot;quoted&quot; &lt;folder&gt;\""));
    assert_well_formed(&xml);

    let mut activity = activity(Sport::Running, 1);
    activity.laps.clear();
    let db = TrainingCenterDatabase {
        folders: None,
        activity_list: Some(ActivityList {
            activities: vec![activity],
            multi_sport_sessions: Vec::new(),
        }),
        workout_list: None,
        course_list: None,
        author: None,
    };
    let error = write(&db, &mut Vec::new()).unwrap_err();
    assert!(error.path().ends_with("Lap"), "{}", error);
}

fn assert_model_error(db: &TrainingCenterDatabase, expected_path: &str) {
    let error = write(db, &mut Vec::new()).unwrap_err();
    assert!(matches!(&error, WriteError::Model { .. }), "{}", error);
    assert!(
        error.path().contains(expected_path),
        "expected path containing {}, got {}",
        expected_path,
        error.path()
    );
}

#[test]
fn xsd_token_constraints_are_checked_after_collapse() {
    let mut db = full_model();
    db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0].name = Some("   ".to_string());
    assert_model_error(&db, "Workout[0].Name");

    let mut db = full_model();
    let application = match db.author.as_mut().unwrap() {
        SourceType::Application(application) => application,
        SourceType::Device(_) => panic!("expected application author"),
    };
    application.lang_id = "  ".to_string();
    assert_model_error(&db, "LangID");

    let mut db = full_model();
    let application = match db.author.as_mut().unwrap() {
        SourceType::Application(application) => application,
        SourceType::Device(_) => panic!("expected application author"),
    };
    application.part_number = "junkABC-12345-ZZjunk".to_string();
    assert_model_error(&db, "PartNumber");
}

#[test]
fn collapsed_token_values_are_accepted() {
    let mut db = full_model();
    db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0].name =
        Some("  Workout          ".to_string());
    let application = match db.author.as_mut().unwrap() {
        SourceType::Application(application) => application,
        SourceType::Device(_) => panic!("expected application author"),
    };
    application.lang_id = " EN ".to_string();
    application.part_number = " ABC-12345-ZZ ".to_string();
    assert_well_formed(&write_xml(&db));
}

#[test]
fn empty_and_whitespace_only_source_names_round_trip() {
    for application_source in [true, false] {
        for raw_name in ["", " \t\n\r "] {
            let mut db = TrainingCenterDatabase {
                folders: None,
                activity_list: None,
                workout_list: None,
                course_list: None,
                author: None,
            };
            let source = if application_source {
                let mut value = application(BuildType::Release);
                value.name = raw_name.to_string();
                SourceType::Application(value)
            } else {
                let mut value = device();
                value.name = raw_name.to_string();
                SourceType::Device(value)
            };
            db.author = Some(source);

            let xml = write_xml(&db);
            assert!(
                xml.contains("<Name></Name>") || xml.contains("<Name/>"),
                "empty canonical source name was not emitted: {}",
                xml
            );
            assert_well_formed(&xml);

            let decoded = read(xml.as_bytes()).unwrap();
            match (application_source, decoded.author) {
                (true, Some(SourceType::Application(value))) => {
                    assert_eq!(value.name, "");
                }
                (false, Some(SourceType::Device(value))) => {
                    assert_eq!(value.name, "");
                }
                _ => panic!("author source type changed during round-trip"),
            }
        }
    }
}

#[test]
fn xsd_identity_constraints_are_checked() {
    let mut db = full_model();
    {
        let steps = db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap()[0]
            .steps
            .as_mut()
            .unwrap();
        let first_id = match &steps[0] {
            StepType::Step(step) => step.step_id.unwrap(),
            StepType::Repeat(_) => panic!("expected first step"),
        };
        match &mut steps[1] {
            StepType::Step(step) => step.step_id = Some(first_id),
            StepType::Repeat(_) => panic!("expected second step"),
        }
    }
    assert_model_error(&db, "StepId");

    let mut db = full_model();
    let first_id = db.activity_list.as_ref().unwrap().activities[0].id;
    db.activity_list.as_mut().unwrap().activities[1].id = first_id;
    assert_model_error(&db, "Activity[1].Id");

    let mut db = full_model();
    let session_id = db.activity_list.as_ref().unwrap().multi_sport_sessions[0].id;
    db.activity_list
        .as_mut()
        .unwrap()
        .multi_sport_sessions
        .push(MultiSportSession {
            id: session_id,
            sports: None,
            notes: None,
        });
    assert_model_error(&db, "MultiSportSession[1].Id");

    let mut db = full_model();
    db.workout_list
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .push(workout());
    assert_model_error(&db, "Workout[1].Name");

    let mut db = full_model();
    let courses = db.course_list.as_mut().unwrap().cources.as_mut().unwrap();
    let first_name = courses[0].name.clone();
    courses[1].name = Some("  ".to_string() + &first_name.unwrap() + "  ");
    assert_model_error(&db, "Course[1].Name");
}

#[test]
fn xsd_keyrefs_are_checked() {
    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .history
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .activity_refs
        .as_mut()
        .unwrap()[0] = datetime(999);
    assert_model_error(&db, "ActivityRef");

    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .history
        .as_mut()
        .unwrap()
        .multi_sport
        .as_mut()
        .unwrap()
        .multisport_activity_refs
        .as_mut()
        .unwrap()[0] = datetime(999);
    assert_model_error(&db, "MultisportActivityRef");

    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .workout_name_refs
        .as_mut()
        .unwrap()[0] = "Missing".to_string();
    assert_model_error(&db, "WorkoutNameRef");

    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .courses
        .as_mut()
        .unwrap()
        .course_folder
        .as_mut()
        .unwrap()
        .course_name_refs
        .as_mut()
        .unwrap()[0] = "Missing".to_string();
    assert_model_error(&db, "CourseNameRef");
}

#[test]
fn workout_folder_names_are_unique_per_parent() {
    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .folders
        .as_mut()
        .unwrap()
        .push(workout_folder("child workout folder"));
    assert_model_error(&db, "Folder[1].Name");
}

#[test]
fn folder_attributes_preserve_whitespace_and_escape_once() {
    let special = "A\tB\nC\rD & < > \" ' привет";
    let expected = "A&#x9;B&#xA;C&#xD;D &amp; &lt; &gt; &quot; &apos; привет";
    for kind in 0..4 {
        let mut db = full_model();
        let folders = db.folders.as_mut().unwrap();
        match kind {
            0 => {
                folders
                    .history
                    .as_mut()
                    .unwrap()
                    .running
                    .as_mut()
                    .unwrap()
                    .name = Some(special.to_string());
            }
            1 => {
                folders
                    .history
                    .as_mut()
                    .unwrap()
                    .multi_sport
                    .as_mut()
                    .unwrap()
                    .name = Some(special.to_string());
            }
            2 => {
                folders
                    .workouts
                    .as_mut()
                    .unwrap()
                    .running
                    .as_mut()
                    .unwrap()
                    .name = Some(special.to_string());
            }
            3 => {
                folders
                    .courses
                    .as_mut()
                    .unwrap()
                    .course_folder
                    .as_mut()
                    .unwrap()
                    .name = Some(special.to_string());
            }
            _ => unreachable!(),
        }
        let xml = write_xml(&db);
        assert!(
            xml.contains(&format!("Name=\"{}\"", expected)),
            "folder kind {} did not use single-pass whitespace escapes: {}",
            kind,
            xml
        );
        assert!(!xml.contains("&amp;#x"), "double escaping in {}", xml);
        assert!(
            name_attributes(&xml)
                .iter()
                .any(|value| value.as_str() == special),
            "parsed folder value changed for kind {}",
            kind
        );
        assert_well_formed(&xml);
    }
}

#[test]
fn text_nodes_preserve_line_endings_and_reject_invalid_xml_characters() {
    let special = "first\rsecond\nthird\t&<>\"'";
    let mut db = full_model();
    db.activity_list.as_mut().unwrap().activities[0].notes = Some(special.to_string());
    let xml = write_xml(&db);
    assert!(xml.contains("first&#xD;second\nthird\t&amp;&lt;&gt;&quot;&apos;"));
    assert!(text_values(&xml, "Notes")
        .iter()
        .any(|value| value.as_str() == special));

    for invalid in [
        '\u{0}', '\u{1}', '\u{B}', '\u{C}', '\u{1F}', '\u{FFFE}', '\u{FFFF}',
    ] {
        let mut db = full_model();
        db.activity_list.as_mut().unwrap().activities[0].notes =
            Some(format!("bad{}value", invalid));
        let error = write(&db, &mut Vec::new()).unwrap_err();
        assert!(matches!(error, WriteError::Model { .. }), "{}", error);
        assert!(error.path().contains("Activity[0].Notes"), "{}", error);
        assert!(error.to_string().contains("XML 1.0"), "{}", error);
    }

    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .name = Some("bad\u{1}value".to_string());
    assert_model_error(&db, "Running.Name");
}

#[test]
fn option_a_identity_distinguishes_preserved_attributes_and_token_duplicates() {
    let bare = |name: &str| WorkoutFolder {
        folders: None,
        workout_name_refs: None,
        name: Some(name.to_string()),
    };
    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .folders = Some(vec![bare("A\tB"), bare("A B")]);
    let xml = write_xml(&db);
    assert!(xml.contains("Name=\"A&#x9;B\""));
    assert!(xml.contains("Name=\"A B\""));
    let values = name_attributes(&xml);
    assert!(values.iter().any(|value| value.as_str() == "A\tB"));
    assert!(values.iter().any(|value| value.as_str() == "A B"));

    let mut db = full_model();
    db.folders
        .as_mut()
        .unwrap()
        .workouts
        .as_mut()
        .unwrap()
        .running
        .as_mut()
        .unwrap()
        .folders = Some(vec![bare("A B"), bare("A B")]);
    assert_model_error(&db, "Folder[1].Name");

    // Equal names in independent parents or sport scopes remain valid.
    let mut db = full_model();
    let workouts = db.folders.as_mut().unwrap().workouts.as_mut().unwrap();
    workouts.running.as_mut().unwrap().folders = Some(vec![bare("same")]);
    workouts.biking.as_mut().unwrap().folders = Some(vec![bare("same")]);
    write_xml(&db);

    let mut db = full_model();
    let workouts = db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap();
    let mut second = workout();
    second.name = Some("  Workout  ".to_string());
    workouts.push(second);
    assert_model_error(&db, "Workout[1].Name");
}

#[test]
fn token_values_and_references_are_emitted_canonically() {
    let mut db = full_model();
    {
        let workouts = db.workout_list.as_mut().unwrap().workouts.as_mut().unwrap();
        workouts[0].name = Some("  Workout  ".to_string());
        if let StepType::Step(step) = &mut workouts[0].steps.as_mut().unwrap()[0] {
            step.name = Some("  Step  ".to_string());
        } else {
            panic!("expected first step");
        }
    }
    {
        let running = db
            .folders
            .as_mut()
            .unwrap()
            .workouts
            .as_mut()
            .unwrap()
            .running
            .as_mut()
            .unwrap();
        for id in running.workout_name_refs.as_mut().unwrap() {
            *id = " Workout ".to_string();
        }
        for child in running.folders.as_mut().unwrap() {
            for id in child.workout_name_refs.as_mut().unwrap() {
                *id = " Workout ".to_string();
            }
        }
    }
    {
        let courses = db.course_list.as_mut().unwrap().cources.as_mut().unwrap();
        courses[0].name = Some("  C0  ".to_string());
        courses[0].course_point.as_mut().unwrap().name = Some("  Point  ".to_string());
        let folder = db
            .folders
            .as_mut()
            .unwrap()
            .courses
            .as_mut()
            .unwrap()
            .course_folder
            .as_mut()
            .unwrap();
        for id in folder.course_name_refs.as_mut().unwrap() {
            *id = " C0 ".to_string();
        }
        for child in folder.folders.as_mut().unwrap() {
            for id in child.course_name_refs.as_mut().unwrap() {
                *id = " C0 ".to_string();
            }
        }
    }
    db.activity_list.as_mut().unwrap().activities[0]
        .training
        .as_mut()
        .unwrap()
        .plan
        .as_mut()
        .unwrap()
        .name = Some("  Plan  ".to_string());
    if let Some(SourceType::Device(device)) = db.activity_list.as_mut().unwrap().activities[0]
        .creator
        .as_mut()
    {
        device.name = "  Device   one  ".to_string();
    }
    match db.author.as_mut().unwrap() {
        SourceType::Application(application) => {
            application.name = "  Unicode   Application  ".to_string();
            application.build.time = Some("  build   time  ".to_string());
            application.build.builder = Some("  builder  ".to_string());
            application.lang_id = " EN ".to_string();
            application.part_number = " ABC-12345-ZZ ".to_string();
        }
        SourceType::Device(_) => panic!("expected application author"),
    }

    let xml = write_xml(&db);
    for expected in [
        "<Name>Workout</Name>",
        "<Name>Step</Name>",
        "<Name>Plan</Name>",
        "<Name>C0</Name>",
        "<Name>Point</Name>",
        "<Name>Unicode Application</Name>",
        "<Name>Device one</Name>",
        "<Time>build time</Time>",
        "<Builder>builder</Builder>",
        "<Id>Workout</Id>",
        "<Id>C0</Id>",
        "<LangID>EN</LangID>",
        "<PartNumber>ABC-12345-ZZ</PartNumber>",
    ] {
        assert!(
            xml.contains(expected),
            "missing canonical value {}",
            expected
        );
    }
    for forbidden in [
        "<Name>  Workout",
        "<Name>  Step",
        "<Name>  Plan",
        "<Name>  C0",
        "<Name>  Point",
        "<Name>  Unicode",
        "<Name>  Device",
        "<Time>  build",
        "<Builder>  builder",
        "<Id> Workout",
        "<Id> C0",
        "<LangID> EN",
        "<PartNumber> ABC",
    ] {
        assert!(
            !xml.contains(forbidden),
            "non-canonical value {}",
            forbidden
        );
    }
}
