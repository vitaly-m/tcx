use chrono::{TimeZone, Utc};
use quick_tcx::*;

pub const EXISTING_TRACKPOINTS: usize = 4_400;
pub const SYNTHETIC_TRACKPOINTS: usize = 17_600;

pub fn synthetic_database(trackpoints: usize) -> TrainingCenterDatabase {
    let start = Utc.timestamp_opt(1_600_000_000, 0).unwrap();
    let points = (0..trackpoints)
        .map(|index| TrackPoint {
            time: start + chrono::Duration::seconds(index as i64),
            position: Some(Position {
                latitude_degrees: 51.5 + index as f64 * 0.000001,
                longitude_degrees: 39.25,
            }),
            altitude_meters: Some(100.0 + index as f64 * 0.01),
            distance_meters: Some(index as f64),
            heart_rate_bpm: Some(120),
            cadence: Some(90),
            sensor_state: Some(SensorState::Present),
            extension: Some(ActivityTrackPointExtension {
                speed: Some(2.5),
                run_cadence: Some(80),
                watts: Some(200),
                cadence_sensor: Some(CadenceSensorType::Bike),
            }),
        })
        .collect();
    let activity = Activity {
        id: start,
        laps: vec![ActivityLap {
            total_time_seconds: trackpoints as f64,
            distance_meters: trackpoints as f64,
            maximum_speed: Some(2.5),
            calories: 500,
            average_heart_rate_bpm: Some(120),
            maximum_heart_rate_bpm: Some(160),
            intensity: Intensity::Active,
            cadence: Some(90),
            trigger_method: TriggerMethod::Manual,
            track_points: points,
            notes: None,
            start_time: start,
            extension: Some(ActivityLapExtension {
                avg_speed: Some(2.5),
                max_bike_cadence: Some(100),
                avg_run_cadence: Some(80),
                max_run_cadence: Some(90),
                steps: Some(10),
                avg_watts: Some(150),
                max_watts: Some(250),
            }),
        }],
        notes: None,
        training: None,
        creator: None,
        sport: Sport::Running,
    };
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

pub fn synthetic_xml(trackpoints: usize) -> Vec<u8> {
    let db = synthetic_database(trackpoints);
    let mut xml = Vec::new();
    write(&db, &mut xml).unwrap();
    xml
}
