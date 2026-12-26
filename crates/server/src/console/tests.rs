// CL5-Monitor-Mix - crates/server/src/console/tests.rs

// ============================================================================================== //
// region: Imports
// ============================================================================================== //

// endregion

// ============================================================================================== //
// region: mod tests
// ============================================================================================== //

#[cfg(test)]
mod tests {
	use std::{
		collections::{
			BTreeSet,
			HashMap,
		},
		sync::Arc,
		time::Duration,
	};

	use tokio::time::{sleep, timeout};
	use tokio::{
		io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
		net::TcpStream,
	};

	use fake_console::FakeConsole;

	use crate::{
		console::{
			BridgeEvent::*,
			constants::*,
			DeviceChange::*,
			ConsoleBridge::*,
			group_levels::*,
			stereo_mix::*,
		},
	};

	fn level(value: &str) -> DeviceChange {
		DeviceChange {
			path: LEVEL.into(),
			input: 0,
			mix: 0,
			value: value.into(),
		}
	}

	#[test]
	fn only_documented_device_controls_reach_rcp() {
		let change = DeviceChange {
			path: "MIXER:Current/Scene/Recall".into(),
			input: 0,
			mix: 0,
			value: "1".into(),
		};
		assert_eq!(
			change.rcp(),
			Err("That control is not available from Monitor Mix.")
		);
	}

	#[test]
	fn device_levels_are_whole_db_or_off() {
		assert_eq!(level("-3").rcp().unwrap(), format!("set {LEVEL} 0 0 -300"));
		assert_eq!(
			level("Off").rcp().unwrap(),
			format!("set {LEVEL} 0 0 -32768")
		);
		assert_eq!(
			level("-3.5").validate(),
			Err("Send level must be a whole dB value or Off.")
		);
	}

	#[test]
	fn whole_db_device_levels_use_the_consoles_hundredth_db_units() {
		for db in -138..=10 {
			assert_eq!(
				level(&db.to_string()).rcp().unwrap(),
				format!("set {LEVEL} 0 0 {}", db * 100)
			);
		}
		for invalid in ["-139", "11", "-3.5", "NaN", "1000"] {
			assert!(level(invalid).rcp().is_err(), "{invalid}");
		}
	}

	#[tokio::test]
	async fn engineer_fractional_level_survives_hydration_and_a_device_move_uses_db_units() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let engineer = TcpStream::connect(address).await.unwrap();
		let mut engineer = BufReader::new(engineer);
		engineer
			.get_mut()
			.write_all(format!("set {LEVEL} 0 0 -350\n").as_bytes())
			.await
			.unwrap();
		let mut reply = String::new();
		engineer.read_line(&mut reply).await.unwrap();
		assert_eq!(reply.trim(), "OK");
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let key = format!("{LEVEL} 0 0");
		assert_eq!(
			bridge.state().await.values.get(&key).map(String::as_str),
			Some("-350")
		);
		bridge.change(level("-3")).await.unwrap();
		timeout(Duration::from_secs(2), async {
			loop {
				if bridge.state().await.values.get(&key).map(String::as_str) == Some("-300") {
					break;
				}
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("the console reports minus three dB, not minus 0.03 dB");
		engineer
			.get_mut()
			.write_all(format!("get {LEVEL} 0 0\n").as_bytes())
			.await
			.unwrap();
		loop {
			reply.clear();
			engineer.read_line(&mut reply).await.unwrap();
			if reply.starts_with("OK get") {
				break;
			}
		}
		assert_eq!(reply.trim(), format!("OK get {LEVEL} 0 0 -300"));
	}

	#[tokio::test]
	async fn pan_requires_stereo_readback_and_keeps_other_sends_unchanged() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut change = DeviceChange {
			path: PAN.into(),
			input: 0,
			mix: 0,
			value: "20".into(),
		};
		assert_eq!(
			bridge.change(change.clone()).await,
			Err("Pan is available only on a stereo-linked mix.")
		);
		for value in ["-64", "64", "1.5", "+1", "01"] {
			change.value = value.into();
			assert!(change.validate().is_err());
		}
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer
			.write_all(format!("set {MIX_ROLE} 0 0 \"StereoL\"\n").as_bytes())
			.await
			.unwrap();
		wait_value(&bridge, &format!("{MIX_ROLE} 0 0"), "\"StereoL\"").await;
		for value in ["-63", "0", "63"] {
			change.value = value.into();
			bridge.change(change.clone()).await.unwrap();
			wait_value(&bridge, &format!("{PAN} 0 0"), value).await;
		}
		assert_eq!(bridge.state().await.values[&format!("{PAN} 0 1")], "0");
		assert_eq!(bridge.state().await.values[&format!("{PAN} 1 0")], "0");
		engineer
			.write_all(format!("set {PAN} 0 0 -17\nset {MIX_ROLE} 0 0 \"Mono\"\n").as_bytes())
			.await
			.unwrap();
		wait_value(&bridge, &format!("{MIX_ROLE} 0 0"), "\"Mono\"").await;
		wait_value(&bridge, &format!("{PAN} 0 0"), "-17").await;
		assert!(bridge.change(change).await.is_err());
		let mut values = HashMap::new();
		for role in ["0", "1", "\"Mono\"", "\"Unknown\""] {
			values.insert(format!("{MIX_ROLE} 0 0"), role.into());
			assert!(!stereo_mix(&values, 0));
		}
		values.insert(format!("{MIX_ROLE} 0 0"), "\"StereoR\"".into());
		assert!(stereo_mix(&values, 0));
	}

	async fn wait_value(bridge: &ConsoleBridge, key: &str, value: &str) {
		timeout(Duration::from_secs(3), async {
			loop {
				if bridge
					.state()
					.await
					.values
					.get(key)
					.is_some_and(|v| v == value)
				{
					break;
				}
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("console readback");
	}

	#[test]
	fn group_deltas_preserve_offsets_and_saturate_only_at_endpoints() {
		let values = [-350, -725, 950, -13750, crate::solo::OFF]
			.into_iter()
			.enumerate()
			.map(|(input, value)| (format!("{LEVEL} {input} 0"), value.to_string()))
			.collect();
		assert_eq!(
			group_levels(0, &[0, 1, 2, 3, 4], 2, &values).unwrap(),
			vec![(0, -150), (1, -525), (2, 1000), (3, -13550)]
		);
		assert_eq!(
			group_levels(0, &[0, 1, 2, 3, 4], -1, &values).unwrap(),
			vec![(0, -450), (1, -825), (2, 850), (3, crate::solo::OFF)]
		);
		assert!(group_levels(0, &[0, 1], 0, &values).unwrap().is_empty());
		for (mix, channels, delta) in [
			(24, vec![0], 1),
			(0, vec![], 1),
			(0, vec![0, 0], 1),
			(0, vec![TOTAL_CHANNELS], 1),
			(0, vec![0, 5], 1),
			(0, vec![0], 150),
		] {
			assert!(group_levels(mix, &channels, delta, &values).is_err());
		}
	}

	#[tokio::test]
	async fn group_moves_readback_and_leave_other_channels_and_mixes_alone() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer.write_all(format!("set {LEVEL} 0 0 -350\nset {LEVEL} 1 0 -725\nset {LEVEL} 2 0 -950\nset {LEVEL} 0 1 -1234\n").as_bytes()).await.unwrap();
		wait_level(&bridge, 0, 1, "-1234").await;
		bridge.group(0, vec![0, 1], 2).await.unwrap();
		wait_level(&bridge, 0, 0, "-150").await;
		wait_level(&bridge, 1, 0, "-525").await;
		wait_level(&bridge, 2, 0, "-950").await;
		wait_level(&bridge, 0, 1, "-1234").await;
		engineer
			.write_all(format!("set {LEVEL} 1 0 -225\n").as_bytes())
			.await
			.unwrap();
		wait_level(&bridge, 1, 0, "-225").await;
		bridge.group(0, vec![0, 1], -1).await.unwrap();
		wait_level(&bridge, 0, 0, "-250").await;
		wait_level(&bridge, 1, 0, "-325").await;
		// During solo, Off members stay Off. Audible member group moves are
		// observed by solo bookkeeping and retained when solo is cleared.
		engineer
			.write_all(format!("set {LEVEL} 79 0 -900\n").as_bytes())
			.await
			.unwrap();
		wait_level(&bridge, 79, 0, "-900").await;
		bridge.solo(0, "Singer".into(), [0].into()).await.unwrap();
		wait_level(&bridge, 79, 0, "-32768").await;
		bridge.group(0, vec![0, 1], 1).await.unwrap();
		wait_level(&bridge, 0, 0, "-150").await;
		bridge
			.solo(0, "Singer".into(), BTreeSet::new())
			.await
			.unwrap();
		wait_level(&bridge, 0, 0, "-150").await;
		wait_level(&bridge, 1, 0, "-325").await;
		assert!(ConsoleBridge::offline().group(0, vec![0], 1).await.is_err());
	}

	async fn wait_level(bridge: &ConsoleBridge, input: u8, mix: u8, value: &str) {
		timeout(Duration::from_secs(5), async {
			while bridge
				.state()
				.await
				.values
				.get(&format!("{LEVEL} {input} {mix}"))
				.map(String::as_str)
				!= Some(value)
			{
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("console level readback");
	}

	#[tokio::test]
	async fn personal_solo_round_trips_and_recall_never_restores_old_levels() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer.write_all(format!("set {LEVEL} 0 0 -350\nset {LEVEL} 1 0 -725\nset {LEVEL} 2 0 -950\nset {LEVEL} 79 0 -500\nset {LEVEL} 1 1 -1234\n").as_bytes()).await.unwrap();
		wait_level(&bridge, 1, 1, "-1234").await;
		bridge.solo(0, "Singer".into(), [0].into()).await.unwrap();
		// Wait for the final write's readback, not a fixed delay after channel 3.
		wait_level(&bridge, 79, 0, "-32768").await;
		assert_eq!(bridge.state().await.solos[&0].owner, "Singer");
		assert!(bridge
			.solo(0, "Other singer".into(), [2].into())
			.await
			.is_err());
		engineer
			.write_all(format!("set {LEVEL} 1 0 -625\n").as_bytes())
			.await
			.unwrap();
		wait_level(&bridge, 1, 0, "-625").await;
		bridge
			.solo(0, "Singer".into(), BTreeSet::new())
			.await
			.unwrap();
		wait_level(&bridge, 2, 0, "-950").await;
		wait_level(&bridge, 1, 0, "-625").await;
		wait_level(&bridge, 0, 0, "-350").await;
		wait_level(&bridge, 1, 1, "-1234").await;
		wait_level(&bridge, 79, 0, "-500").await;
		bridge.solo(0, "Singer".into(), [1].into()).await.unwrap();
		wait_level(&bridge, 0, 0, "-32768").await;
		fake.recall_scene(2).await.unwrap();
		timeout(Duration::from_secs(30), async {
			loop {
				let state = bridge.state().await;
				if state.scene_number == Some(2) && bridge.is_connected() && state.solos.is_empty()
				{
					break;
				}
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.unwrap();
		assert_eq!(
			bridge.state().await.solo_notice.as_deref(),
			Some("Scene changed — solo cleared")
		);
		bridge
			.solo(0, "Singer".into(), BTreeSet::new())
			.await
			.unwrap();
		wait_level(&bridge, 0, 0, "-1200").await;
		sleep(Duration::from_millis(100)).await;
		assert_eq!(
			bridge.state().await.values[&format!("{LEVEL} 0 0")],
			"-1200"
		);
	}

	#[tokio::test]
	async fn reconnect_restores_saved_solo_levels_but_keeps_desk_changes() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer
			.write_all(
				format!(
					"set {LEVEL} 0 0 -350\nset {LEVEL} 1 0 -725\nset {LEVEL} 2 0 -950\nset {LEVEL} 79 0 -500\n"
				)
				.as_bytes(),
			)
			.await
			.unwrap();
		wait_level(&bridge, 79, 0, "-500").await;
		bridge.solo(0, "Singer".into(), [0].into()).await.unwrap();
		wait_level(&bridge, 79, 0, "-32768").await;

		fake.drop_connections();
		timeout(Duration::from_secs(5), async {
			while bridge.is_connected() {
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("bridge observes the dropped connection");
		fake.set_level_during_outage(1, 0, -625).await;

		timeout(Duration::from_secs(30), async {
			while !bridge.is_connected()
				|| bridge.state().await.values.get(&format!("{LEVEL} 79 0")) != Some(&"-500".into())
			{
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("bridge restores the saved mix after hydration");
		let state = bridge.state().await;
		assert_eq!(state.values[&format!("{LEVEL} 0 0")], "-350");
		assert_eq!(state.values[&format!("{LEVEL} 1 0")], "-625");
		assert_eq!(state.values[&format!("{LEVEL} 2 0")], "-950");
		assert_eq!(state.values[&format!("{LEVEL} 79 0")], "-500");
		assert!(state.solos.is_empty());
		assert_eq!(
			state.solo_notice.as_deref(),
			Some("Sound desk reconnected — your full mix is back.")
		);
		// One bridge reconnect plus the one desk-side test client.
		assert_eq!(fake.total_connections().await, 3);
	}

	#[tokio::test]
	async fn reconnect_retries_remaining_solo_restores_after_a_restore_drop() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let values = (0..TOTAL_CHANNELS)
			.map(|input| format!("set {LEVEL} {input} 0 -350\n"))
			.collect::<String>();
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer.write_all(values.as_bytes()).await.unwrap();
		wait_level(&bridge, 79, 0, "-350").await;
		bridge.solo(0, "Singer".into(), [0].into()).await.unwrap();
		wait_level(&bridge, 79, 0, "-32768").await;

		fake.drop_connections();
		timeout(Duration::from_secs(5), async {
			while bridge.is_connected() {
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("bridge observes the initial drop");
		fake.drop_after_set_commands(1).await;

		timeout(Duration::from_secs(60), async {
			while !bridge.is_connected()
				|| bridge.state().await.values.get(&format!("{LEVEL} 79 0")) != Some(&"-350".into())
			{
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("a second reconnect restores sends left Off by the interrupted restore");
		let state = bridge.state().await;
		assert!(state.solos.is_empty());
		assert_eq!(
			state.solo_notice.as_deref(),
			Some("Sound desk reconnected — your full mix is back.")
		);
		assert!(
			fake.total_connections().await >= 4,
			"bridge made a retry after the restore drop"
		);
	}

	async fn ready(bridge: &ConsoleBridge) {
		timeout(Duration::from_secs(30), async {
			while !bridge.is_connected() {
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("bridge hydrates from the fake console");
	}

	#[tokio::test]
	async fn one_bridge_hydrates_once_and_coalesces_device_writes() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		assert_eq!(fake.total_connections().await, 1);
		assert_eq!(
			bridge.state().await.values.get(&format!("{LEVEL} 0 0")),
			Some(&"-32768".to_owned())
		);
		let hydrated = bridge.state().await;
		assert_eq!(hydrated.scene_number, Some(1));
		assert_eq!(hydrated.scene_name.as_deref(), Some("Soundcheck"));
		let mut events = bridge.subscribe();
		bridge.change(level("-3")).await.unwrap();
		bridge.change(level("-2")).await.unwrap();
		timeout(Duration::from_secs(1), async {
			loop {
				if matches!(events.recv().await, Ok(BridgeEvent::Value { value, .. }) if value == "-200") { break; }
			}
		}).await.expect("latest coalesced write reaches the fake console");
		assert_eq!(fake.total_connections().await, 1);
	}

	#[tokio::test]
	async fn fifty_browser_subscribers_share_one_bridge_and_receive_console_changes() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut browsers: Vec<_> = (0..50).map(|_| bridge.subscribe()).collect();
		bridge.change(level("-3")).await.unwrap();
		for browser in &mut browsers {
			timeout(Duration::from_millis(200), async {
				loop {
					if matches!(browser.recv().await, Ok(BridgeEvent::Value { value, .. }) if value == "-300") {
						break;
					}
				}
			})
			.await
			.expect("each browser receives the shared bridge update");
		}
		assert_eq!(fake.total_connections().await, 1);
	}

	#[tokio::test]
	async fn quoted_multi_word_labels_hydrate_and_notify_the_bridge() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let key = format!("{INPUT_NAME} 0 0");

		let engineer = TcpStream::connect(address).await.unwrap();
		let mut engineer = BufReader::new(engineer);
		engineer
			.get_mut()
			.write_all(format!("set {INPUT_NAME} 0 0 \"Lead Vocal\"\n").as_bytes())
			.await
			.unwrap();
		let mut response = String::new();
		engineer.read_line(&mut response).await.unwrap();
		assert_eq!(response.trim(), "OK");
		drop(engineer);

		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		assert_eq!(
			bridge.state().await.values.get(&key),
			Some(&"\"Lead Vocal\"".to_owned()),
			"hydration retains the complete quoted label"
		);

		let mut events = bridge.subscribe();
		let mut engineer = TcpStream::connect(address).await.unwrap();
		engineer
			.write_all(format!("set {INPUT_NAME} 0 0 \"Lead Guitar\"\n").as_bytes())
			.await
			.unwrap();
		timeout(Duration::from_secs(1), async {
			loop {
				if matches!(events.recv().await, Ok(BridgeEvent::Value { key: event_key, value }) if event_key == key && value == "\"Lead Guitar\"") {
					break;
				}
			}
		})
		.await
		.expect("a quoted multi-word label reaches bridge subscribers");
	}

	#[tokio::test]
	async fn recall_rehydrates_and_a_dropped_connection_reconnects() {
		let fake = Arc::new(FakeConsole::new());
		let address = fake.clone().listen("127.0.0.1:0").await.unwrap();
		let bridge = ConsoleBridge::start(address.to_string());
		ready(&bridge).await;
		let mut events = bridge.subscribe();
		fake.recall_scene(2).await.unwrap();
		timeout(Duration::from_secs(30), async {
			loop {
				if matches!(events.recv().await, Ok(BridgeEvent::SceneRecalled { number: 2, name: Some(name) }) if name == "Show") {
					break;
				}
			}
		})
		.await
		.expect("scene recall reaches every subscriber");
		timeout(Duration::from_secs(30), async {
			loop {
				if bridge.state().await.scene_number == Some(2) && bridge.is_connected() {
					break;
				}
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("recall rehydrates before writes resume");

		fake.drop_connections();
		timeout(Duration::from_secs(30), async {
			loop {
				if fake.total_connections().await >= 2 && bridge.is_connected() {
					break;
				}
				sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.expect("bridge reconnects after a console drop");
	}
}

// endregion
// ============================================================================================== //