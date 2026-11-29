using System.ComponentModel;
using System.IO;
using System.Reflection;
using System.Text.Json;
using System.Windows.Threading;
using TS6_SpeakerOverlay;
using TS6_SpeakerOverlay.Helpers;
using TS6_SpeakerOverlay.Models;
using TS6_SpeakerOverlay.Services;
using TS6_SpeakerOverlay.ViewModels;

internal static class StabilityChecks
{
    private static int _checks;
    private static void Check(bool condition, string name)
    {
        if (!condition) throw new InvalidOperationException("FAIL: " + name);
        _checks++;
        Console.WriteLine("PASS: " + name);
    }

    internal static int Run()
    {
        _checks = 0;
        LockSyncChecks();
        ConfigSaverChecks();
        UserModelChecks();
        AppConfigBrushChecks();
        ProcessDiscoveryResilienceChecks();
        ConnectionManagerThreadChecks();
        PropertyParsingChecks();
        ViewModelDisposalChecks();
        Release180FeatureChecks();
        return _checks;
    }

    private static void Pump(int milliseconds)
    {
        var frame = new DispatcherFrame();
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(milliseconds) };
        timer.Tick += (_, _) => { timer.Stop(); frame.Continue = false; };
        timer.Start();
        Dispatcher.PushFrame(frame);
    }

    private static void LockSyncChecks()
    {
        const BindingFlags privateInstance = BindingFlags.Instance | BindingFlags.NonPublic;
        using var service = new Ts6Service(65534, false);
        using var vm = new MainViewModel(new AppConfig { Language = "en-US", IsLocked = true }, service, false);
        var window = new MainWindow(vm, enableShellIntegration: false);
        try
        {
            Check(window.InputBindings.Count == 0, "main window has no duplicate Ctrl+L KeyBinding");

            TrayIconHelper? tray = new(window, () => vm.IsOverlayLocked,
                () => vm.IsOverlayLocked = true,
                () => vm.IsOverlayLocked = false,
                () => { }, () => { }, value => tray = value);
            typeof(MainWindow).GetField("_trayIcon", privateInstance)!.SetValue(window, tray);
            var lockItem = (System.Windows.Forms.ToolStripMenuItem)typeof(TrayIconHelper)
                .GetField("_lockMenuItem", privateInstance)!.GetValue(tray)!;
            var unlockItem = (System.Windows.Forms.ToolStripMenuItem)typeof(TrayIconHelper)
                .GetField("_unlockMenuItem", privateInstance)!.GetValue(tray)!;

            // Initial locked state before toggling.
            Check(vm.IsOverlayLocked && !lockItem.Available && unlockItem.Available,
                "initial locked state exposes unlock menu item in tray");

            // Simulate Reset/Command unlocking via ViewModel (previously skipped tray icon update).
            vm.ToggleLockStateCommand.Execute(window);
            Check(!vm.IsOverlayLocked && lockItem.Available && !unlockItem.Available,
                "unlocking via ToggleLockStateCommand synchronizes tray icon and menu state");

            vm.ToggleLockStateCommand.Execute(null);
            Check(vm.IsOverlayLocked && !lockItem.Available && unlockItem.Available,
                "locking via ToggleLockStateCommand with null window safely synchronizes tray icon state");
        }
        finally
        {
            window.Close();
        }
    }

    private static void ConfigSaverChecks()
    {
        int writes = 0;
        using (var saver = new DebouncedSaver(() => Interlocked.Increment(ref writes), TimeSpan.FromMilliseconds(80)))
        {
            for (int i = 0; i < 25; i++) saver.Schedule();
            Thread.Sleep(220);
            Check(Volatile.Read(ref writes) == 1, "rapid config updates coalesce into a single debounced write");

            saver.Schedule();
            saver.Flush();
            Check(Volatile.Read(ref writes) == 2, "explicit flush writes pending config changes immediately");
            Thread.Sleep(150);
            Check(Volatile.Read(ref writes) == 2, "flushed config write does not fire again after debounce delay");

            saver.Schedule();
            saver.CancelPending();
            Thread.Sleep(150);
            Check(Volatile.Read(ref writes) == 2, "cancelling pending save suppresses delayed write");
        }

        string tempDir = Path.Combine(Path.GetTempPath(), "ts6-overlay-config-test-" + Guid.NewGuid().ToString("N"));
        string tempPath = Path.Combine(tempDir, "config.json");
        try
        {
            var tasks = Enumerable.Range(0, 16).Select(index => Task.Run(() =>
            {
                var config = new AppConfig { FontSize = 12 + (index % 10), RemoteAppPort = 5900 + index };
                ConfigService.SaveToPath(config, tempPath);
            })).ToArray();
            Task.WaitAll(tasks);
            string json = File.ReadAllText(tempPath);
            var parsed = JsonSerializer.Deserialize<AppConfig>(json);
            Check(parsed != null && parsed.RemoteAppPort is >= 5900 and <= 5915,
                "concurrent config saves remain thread-safe and produce valid JSON");
        }
        finally
        {
            if (Directory.Exists(tempDir)) Directory.Delete(tempDir, recursive: true);
        }
    }

    private static void UserModelChecks()
    {
        string minHashColor = User.ColorForHash(int.MinValue);
        Check(minHashColor.StartsWith('#') && minHashColor.Length == 7,
            "User.ColorForHash handles int.MinValue without OverflowException");
        Check(User.ColorForHash(-1).StartsWith('#') && User.ColorForHash(int.MaxValue).StartsWith('#'),
            "User.ColorForHash handles boundary hash values safely");

        var user = new User();
        var changed = new List<string?>();
        user.PropertyChanged += (_, args) => changed.Add(args.PropertyName);
        user.Name = "Alice";
        Check(changed.Contains(nameof(User.Initials)) && changed.Contains(nameof(User.NameColor)),
            "changing User.Name notifies both Initials and NameColor");

        user.IsTalking = true;
        Check(user.IsTalkerVisible, "speaking immediately marks talker visible");
        user.IsTalking = false;
        Pump(80);
        user.IsTalking = true;
        Pump(240);
        Check(user.IsTalkerVisible, "resuming speech cancels pending hide timer");
        user.IsTalking = false;
        Pump(360);
        object? delayField = typeof(User).GetField("_talkVisibilityDelay", BindingFlags.Instance | BindingFlags.NonPublic)!.GetValue(user);
        Check(!user.IsTalkerVisible && delayField == null,
            "speech hide timer hides talker and clears its CancellationTokenSource after completion");
    }

    private static void AppConfigBrushChecks()
    {
        var config = new AppConfig();
        var brush1 = config.TalkingBrush;
        var brush2 = config.TalkingBrush;
        var surface1 = config.TalkingSurfaceBrush;
        var surface2 = config.TalkingSurfaceBrush;
        var glow1 = config.TalkingGlowEffect;
        var glow2 = config.TalkingGlowEffect;

        Check(brush1.IsFrozen && surface1.IsFrozen && glow1.IsFrozen,
            "AppConfig talking brushes and glow effect are frozen");
        Check(ReferenceEquals(brush1, brush2) && ReferenceEquals(surface1, surface2) && ReferenceEquals(glow1, glow2),
            "AppConfig caches frozen talking brushes and glow effect for unchanged color");

        config.TalkingColor = "#58BEFF";
        var updatedBrush = config.TalkingBrush;
        Check(!ReferenceEquals(brush1, updatedBrush) && updatedBrush.IsFrozen && updatedBrush.Color.R == 0x58,
            "changing TalkingColor invalidates cache and produces a new frozen brush");
    }

    private static void ProcessDiscoveryResilienceChecks()
    {
        var mixed = new (int Id, int Session, Func<string?> Path)[]
        {
            (10, 1, () => throw new InvalidOperationException("Process exited")),
            (20, 1, () => throw new Win32Exception(5, "Access is denied")),
            (30, 2, () => @"C:\Program Files\TeamSpeak\TeamSpeak.exe"),
            (40, 1, () => @"C:\Program Files\TeamSpeak\TeamSpeak.exe")
        };
        var ids = WindowsTs6PortDiscovery.SelectTrustedProcessIds(
            mixed, p => p.Id, p => p.Session, p => p.Path(), currentSessionId: 1, verifyPublisher: _ => true);
        Check(ids.SequenceEqual([40]),
            "exited or elevated TeamSpeak process does not abort inspection of accessible TeamSpeak processes");

        var onlyDenied = new (int Id, int Session, Func<string?> Path)[]
        {
            (20, 1, () => throw new Win32Exception(5, "Access is denied"))
        };
        bool threwAccessDenied = false;
        try
        {
            _ = WindowsTs6PortDiscovery.SelectTrustedProcessIds(
                onlyDenied, p => p.Id, p => p.Session, p => p.Path(), currentSessionId: 1, verifyPublisher: _ => true);
        }
        catch (Win32Exception) { threwAccessDenied = true; }
        Check(threwAccessDenied,
            "access denial on all TeamSpeak processes still reports inspection failure rather than not-running");

        var onlyExited = new (int Id, int Session, Func<string?> Path)[]
        {
            (10, 1, () => throw new InvalidOperationException("Process exited"))
        };
        var emptyIds = WindowsTs6PortDiscovery.SelectTrustedProcessIds(
            onlyExited, p => p.Id, p => p.Session, p => p.Path(), currentSessionId: 1, verifyPublisher: _ => true);
        Check(emptyIds.Count == 0,
            "exited TeamSpeak processes yield empty trusted PID list without failing inspection");
    }

    private static void ConnectionManagerThreadChecks()
    {
        var endpoint = new Ts6Endpoint("127.0.0.1", 6200, 100);
        int inDispatch = 0;
        bool ownerCheckRanInsideDispatch = false;
        var discovery = new InspectingDiscovery(new(true, true, [endpoint]), () =>
        {
            if (Volatile.Read(ref inDispatch) > 0) ownerCheckRanInsideDispatch = true;
        });

        using var manager = new Ts6ConnectionManager(
            discovery,
            _ => new AutoPortConnectionChecks.Connection(),
            automatic: true,
            configuredPort: 6200,
            detectionInterval: TimeSpan.FromHours(1),
            dispatch: action =>
            {
                Interlocked.Increment(ref inDispatch);
                try { action(); }
                finally { Interlocked.Decrement(ref inDispatch); }
            });

        manager.StartAsync().GetAwaiter().GetResult();
        Check(discovery.OwnerChecks >= 2 && !ownerCheckRanInsideDispatch,
            "Ts6ConnectionManager runs IsOwnedByTeamSpeak outside UI dispatch");
    }

    private sealed class InspectingDiscovery(Ts6DiscoveryResult result, Action onOwnerCheck) : ITs6PortDiscovery
    {
        internal int OwnerChecks;
        public Task<Ts6DiscoveryResult> DiscoverAsync(CancellationToken token) => Task.FromResult(result);
        public bool IsOwnedByTeamSpeak(Ts6Endpoint endpoint)
        {
            Interlocked.Increment(ref OwnerChecks);
            onOwnerCheck();
            return result.Candidates.Contains(endpoint);
        }
    }

    private static void PropertyParsingChecks()
    {
        Check(Ts6Service.TryGetBool(JsonSerializer.SerializeToNode(true), out bool b1) && b1, "TryGetBool parses JSON true");
        Check(Ts6Service.TryGetBool(JsonSerializer.SerializeToNode(1), out bool b2) && b2, "TryGetBool parses numeric 1 as true");
        Check(Ts6Service.TryGetBool(JsonSerializer.SerializeToNode(0), out bool b3) && !b3, "TryGetBool parses numeric 0 as false");
        Check(Ts6Service.TryGetBool(JsonSerializer.SerializeToNode("true"), out bool b4) && b4, "TryGetBool parses string 'true'");
        Check(!Ts6Service.TryGetBool(JsonSerializer.SerializeToNode(new { bad = 1 }), out _), "TryGetBool rejects non-scalar JSON safely");

        using var service = new Ts6Service(65534, false);
        var handleMessage = typeof(Ts6Service).GetMethod("HandleMessage", BindingFlags.Instance | BindingFlags.NonPublic)!;
        handleMessage.Invoke(service, [JsonSerializer.Serialize(new
        {
            type = "auth",
            payload = new
            {
                connections = new[]
                {
                    new
                    {
                        id = 1, clientId = 1,
                        properties = new { uniqueIdentifier = "fixture", name = "Fixture" },
                        clientInfos = new object[]
                        {
                            new { id = 1, channelId = "10", properties = new { nickname = "Self" } },
                            new { id = 2, channelId = "10", properties = new { nickname = "Friend", inputMuted = false, outputMuted = false, away = false } }
                        }
                    }
                }
            }
        })]);

        bool? observedInput = null, observedOutput = null, observedAway = null;
        int snapshotEvents = 0;
        service.OnUserPropertiesChanged += (_, _, input, output, away) =>
        {
            observedInput = input;
            observedOutput = output;
            observedAway = away;
        };
        service.OnServersUpdated += _ => snapshotEvents++;

        // Feed mixed numeric, string, and malformed property types plus flagAvatar.
        handleMessage.Invoke(service, ["""
            {"type":"clientPropertiesUpdated","payload":{"connectionId":1,"clientId":2,"properties":{"inputMuted":1,"outputMuted":"true","away":{"unexpected":true},"flagAvatar":"hash123"}}}
            """]);
        Check(observedInput == true && observedOutput == true && observedAway == null && snapshotEvents == 1,
            "HandlePropertiesUpdated parses numeric/string booleans safely without aborting avatar updates on malformed fields");
    }

    private static void ViewModelDisposalChecks()
    {
        var peer = new AutoPortConnectionChecks.Connection();
        using var vm = new MainViewModel(new AppConfig { Language = "en-US", EnableNotifications = true }, peer, false);
        peer.PublishSnapshot();
        peer.Drop();
        vm.Dispose();
        // Wait past the 500ms disconnect delay and fire late callbacks after disposal.
        Pump(600);
        peer.PublishSnapshot();
        peer.RaiseTraffic();
        Check(!vm.IsConnected, "disposing MainViewModel cancels pending disconnect delay and ignores late callbacks safely");
    }

    private static void Release180FeatureChecks()
    {
        // 1. Config roundtrip, clamping, and reset for v1.8.0 options.
        var config = new AppConfig
        {
            PrioritizeSpeakers = true,
            HorizontalAvatarOnly = true,
            MaxVisibleUsers = 8,
            EnableGlobalHotkeys = true
        };
        var restored = JsonSerializer.Deserialize<AppConfig>(JsonSerializer.Serialize(config))!;
        Check(restored.PrioritizeSpeakers && restored.HorizontalAvatarOnly && restored.MaxVisibleUsers == 8 && restored.EnableGlobalHotkeys,
            "v1.8.0 config options survive JSON roundtrip");
        config.MaxVisibleUsers = -5;
        Check(config.MaxVisibleUsers == 0, "negative MaxVisibleUsers clamps to 0 (unlimited)");
        config.MaxVisibleUsers = 99;
        Check(config.MaxVisibleUsers == 30, "excessive MaxVisibleUsers clamps to 30");
        config.ResetDefaults();
        Check(!config.PrioritizeSpeakers && !config.HorizontalAvatarOnly && config.MaxVisibleUsers == 0 && !config.EnableGlobalHotkeys,
            "ResetDefaults restores all v1.8.0 options");

        // 2. Speaker prioritization and visible member capping with active speaker preservation.
        var t1 = new DateTime(2026, 11, 29, 10, 0, 1, DateTimeKind.Utc);
        var t2 = new DateTime(2026, 11, 29, 10, 0, 5, DateTimeKind.Utc);
        var members = new[]
        {
            new User { ClientId = 1, Name = "Alice", ChannelId = "10", LastTalkTime = t1 },
            new User { ClientId = 2, Name = "Bob", ChannelId = "10", LastTalkTime = t2 },
            new User { ClientId = 3, Name = "Charlie", ChannelId = "10" },
            new User { ClientId = 4, Name = "Zoe", ChannelId = "10", IsTalking = true, LastTalkTime = t2 }
        };
        var prioritized = MainViewModel.OrderChannelUsers(members, prioritizeSpeakers: true, maxVisibleUsers: 2, out int overflow1);
        Check(overflow1 == 2 && prioritized.Select(u => u.Name).SequenceEqual(["Zoe", "Bob"]),
            "PrioritizeSpeakers places active and most-recent speakers first under a member cap");

        var cappedAlpha = MainViewModel.OrderChannelUsers(members, prioritizeSpeakers: false, maxVisibleUsers: 2, out int overflow2);
        Check(overflow2 == 2 && cappedAlpha.Select(u => u.Name).SequenceEqual(["Alice", "Zoe"]),
            "alphabetical member cap still keeps active speakers visible");

        // 3. Horizontal avatar-only layout flag, notification cap, and converters.
        using var service = new Ts6Service(65534, false);
        using var vm = new MainViewModel(new AppConfig { Language = "en-US", EnableNotifications = true }, service, false);
        vm.Config.HorizontalAvatarOnly = true;
        Check(!vm.IsHorizontalAvatarLayout, "horizontal avatar layout stays inactive outside AvatarOnly mode");
        vm.Config.AvatarDisplayMode = AvatarMode.AvatarOnly;
        Check(vm.IsHorizontalAvatarLayout, "horizontal avatar layout activates in AvatarOnly mode");

        for (int i = 1; i <= 6; i++)
            vm.PushNotification($"Event {i}", "#4FCD8E", "●");
        Check(vm.Notifications.Count == 4 && vm.Notifications[0].Message == "Event 3" && vm.Notifications[^1].Message == "Event 6",
            "overlay notifications are capped at four simultaneous items");

        var fontConverter = new AvatarInitialsFontSizeConverter();
        Check((double)fontConverter.Convert(38.0, typeof(double), null!, System.Globalization.CultureInfo.InvariantCulture) >= 16.0,
            "avatar initials scale up for larger avatars");
        var colorConverter = new ColorMatchConverter();
        Check((bool)colorConverter.Convert(["#19b889", "#19B889"], typeof(bool), null!, System.Globalization.CultureInfo.InvariantCulture),
            "ColorMatchConverter matches talking colors case-insensitively");

        // 4. TS6 server disconnect status=0 clears stale server roster immediately.
        var handleMessage = typeof(Ts6Service).GetMethod("HandleMessage", BindingFlags.Instance | BindingFlags.NonPublic)!;
        List<Ts6Server>? latestServers = null;
        service.OnServersUpdated += servers => latestServers = servers;
        handleMessage.Invoke(service, [JsonSerializer.Serialize(new
        {
            type = "auth",
            payload = new
            {
                connections = new[]
                {
                    new
                    {
                        id = 7, clientId = 1,
                        properties = new { uniqueIdentifier = "srv-7", name = "Main Server" },
                        clientInfos = new[] { new { id = 1, channelId = "10", properties = new { nickname = "Self" } } }
                    }
                }
            }
        })]);
        Check(latestServers?.Count == 1, "auth snapshot populates server cache before disconnect check");
        handleMessage.Invoke(service, ["""{"type":"connectStatusChanged","payload":{"connectionId":7,"status":0}}"""]);
        Check(latestServers?.Count == 0, "connectStatusChanged status=0 removes the disconnected server immediately");

        // 5. Dual-member preview reacts to ShowOnlyTalking & LogViewer search filters entries.
        vm.Config.AvatarDisplayMode = AvatarMode.Avatar;
        var settings = new TS6_SpeakerOverlay.Views.SettingsWindow(vm);
        var root = (System.Windows.FrameworkElement)settings.Content;
        root.Measure(new System.Windows.Size(960, 720));
        root.Arrange(new System.Windows.Rect(0, 0, 960, 720));
        root.UpdateLayout();
        var silentRow = (System.Windows.FrameworkElement)settings.FindName("PreviewSilentRow");
        Check(silentRow.Visibility == System.Windows.Visibility.Visible,
            "live settings preview displays silent second member by default");
        vm.Config.ShowOnlyTalking = true;
        root.UpdateLayout();
        Check(silentRow.Visibility == System.Windows.Visibility.Collapsed,
            "live settings preview hides silent second member when ShowOnlyTalking is enabled");
        settings.Close();

        var logs = new TS6_SpeakerOverlay.Views.LogViewerWindow(errorsOnly => UtilityPolishChecks.FixtureEntries(errorsOnly));
        var searchBox = (System.Windows.Controls.TextBox)logs.FindName("LogSearchInput");
        searchBox.Text = "timed out";
        Check(logs.LogTextBox.Text.Contains("timed out") && !logs.LogTextBox.Text.Contains("overlay started"),
            "log viewer search filters entries case-insensitively");
        searchBox.Text = "";
        Check(logs.LogTextBox.Text.Contains("overlay started"),
            "clearing log viewer search restores all entries");
        logs.Close();
    }
}
