using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using TS6_SpeakerOverlay.Models;
using TS6_SpeakerOverlay.Helpers;
using TS6_SpeakerOverlay.Services;

namespace TS6_SpeakerOverlay.ViewModels
{
    public partial class MainViewModel : ObservableObject, System.IDisposable
    {
        public ObservableCollection<User> Users { get; } = new();
        public ObservableCollection<Notification> Notifications { get; } = new();
        public ObservableCollection<Ts6Server> Servers { get; } = new();
        
        public AppConfig Config { get; }
        public IReadOnlyList<OverlayFontOption> NameFonts => OverlayFontCatalog.ForSelection(Config.NameFontFamily)
            .Where(font => font.FamilyName == Config.NameFontFamily || OverlayFontCatalog.Matches(font, NameFontSearch))
            .ToArray();
        public bool HasNoNameFontMatches => !string.IsNullOrWhiteSpace(NameFontSearch)
            && !OverlayFontCatalog.ForSelection(Config.NameFontFamily).Any(font => OverlayFontCatalog.Matches(font, NameFontSearch));
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(NameFonts))]
        [NotifyPropertyChangedFor(nameof(HasNoNameFontMatches))]
        private string _nameFontSearch = string.Empty;

        [RelayCommand]
        private void ClearNameFontSearch() => NameFontSearch = string.Empty;

        private void NameFontConfigChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args)
        {
            if (args.PropertyName != nameof(AppConfig.NameFontFamily)) return;
            // A ComboBox selection writes this property while its selection
            // transaction is active. Replacing ItemsSource inside that same
            // transaction can write null back and recursively reset the font.
            var dispatcher = System.Windows.Application.Current?.Dispatcher;
            if (dispatcher == null || dispatcher.HasShutdownStarted || dispatcher.HasShutdownFinished) return;
            dispatcher.BeginInvoke(
                System.Windows.Threading.DispatcherPriority.DataBind, new Action(() =>
                {
                    if (_isDisposed) return;
                    OnPropertyChanged(nameof(NameFonts));
                    OnPropertyChanged(nameof(HasNoNameFontMatches));
                }));
        }

        private void DispatchOnUi(Action action)
        {
            if (_isDisposed) return;
            var dispatcher = System.Windows.Application.Current?.Dispatcher;
            if (dispatcher == null || dispatcher.HasShutdownStarted || dispatcher.HasShutdownFinished) return;
            try
            {
                if (dispatcher.CheckAccess())
                {
                    if (!_isDisposed) action();
                }
                else
                {
                    dispatcher.Invoke(() =>
                    {
                        if (!_isDisposed) action();
                    });
                }
            }
            catch (OperationCanceledException) { }
            catch (ObjectDisposedException) { }
        }
        public event Action<OverlayPosition>? PositionPresetRequested;

        [RelayCommand]
        private void MoveOverlay(OverlayPosition preset)
        {
            if (_isDisposed || !Enum.IsDefined(preset)) return;
            var alignment = OverlayGeometry.AlignmentFor(preset);
            Config.UserListAlignment = alignment.Vertical;
            Config.UserListHorizontalAlignment = alignment.Horizontal;
            Config.PositionPreset = preset;
            PositionPresetRequested?.Invoke(preset);
        }
        private readonly ITs6Connection _tsService;
        private readonly Ts6ConnectionManager? _connectionManager;
        private Ts6PortState _portState = Ts6PortState.Searching;
        private bool _savingDetectedPort;
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(PortDetectionStatusText))]
        private int? _activeRemoteAppPort;
        public bool IsPortReserved => _portState == Ts6PortState.PortReserved;
        public string PortDetectionStatusText => _connectionManager == null
            ? LanguageHelper.GetString(IsConnected ? "Lang_Status_Connected" : "Lang_Status_RemoteUnavailable")
            : _portState switch
            {
                Ts6PortState.WaitingForTeamSpeak => LanguageHelper.GetString("Lang_Port_WaitingTS"),
                Ts6PortState.Searching => LanguageHelper.GetString("Lang_Port_Searching"),
                Ts6PortState.Connecting => LanguageHelper.GetString("Lang_Port_Connecting"),
                Ts6PortState.Connected => string.Format(LanguageHelper.GetString("Lang_Port_Connected"), ActiveRemoteAppPort?.ToString() ?? "—"),
                Ts6PortState.PortReserved => string.Format(LanguageHelper.GetString(
                    Config.AutoDetectRemoteAppPort ? "Lang_Port_ReservedRemembered" : "Lang_Port_Reserved"),
                    Config.RemoteAppPort, _connectionManager.ReservedFamilies),
                Ts6PortState.NoRemoteAppListener => LanguageHelper.GetString("Lang_Port_NoListener"),
                Ts6PortState.AmbiguousCandidates => LanguageHelper.GetString("Lang_Port_Ambiguous"),
                Ts6PortState.AuthorizationRequired => LanguageHelper.GetString("Lang_Port_Authorization"),
                _ => LanguageHelper.GetString("Lang_Port_InspectionFailed")
            };

        private bool CanDetectRemoteApp() => _connectionManager != null && !_isDisposed;
        [RelayCommand(CanExecute = nameof(CanDetectRemoteApp))]
        private Task DetectRemoteAppAsync() =>
            _connectionManager?.DetectNowAsync(restartSession: !IsConnected) ?? Task.CompletedTask;

        private void ApplyPortState(Ts6PortState state)
        {
            if (_isDisposed) return;
            _portState = state;
            OnPropertyChanged(nameof(IsPortReserved));
            ActiveRemoteAppPort = _connectionManager?.ActivePort;
            OnPropertyChanged(nameof(PortDetectionStatusText));
            if (!IsConnected && state != Ts6PortState.Connected) ConnectionStatus = PortDetectionStatusText;
        }

        private void RememberEndpoint(Ts6Endpoint endpoint)
        {
            if (_isDisposed || !Config.AutoDetectRemoteAppPort) return;
            _savingDetectedPort = true;
            try { Config.RemoteAppPort = endpoint.Port; }
            finally { _savingDetectedPort = false; }
        }

        private async void ConnectionConfigChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args)
        {
            if (_isDisposed || _savingDetectedPort || _connectionManager == null ||
                args.PropertyName is not (nameof(AppConfig.AutoDetectRemoteAppPort) or nameof(AppConfig.RemoteAppPort))) return;
            try { await _connectionManager.ConfigureAsync(Config.AutoDetectRemoteAppPort, Config.RemoteAppPort); }
            catch (Exception error) { AppLogger.Error("Unable to apply the Remote Apps port setting.", error); }
        }
        private int _currentConnectionId;
        private string _currentChannelId = "";
        private bool _isUpdatingServerSelection;
        private CancellationTokenSource? _manualRefreshCancellation;
        private bool _isDisposed;
        private readonly UpdateService _updateService;
        private readonly CancellationTokenSource _updateLifetime = new();
        private ReleaseInfo? _latestRelease;
        public string CurrentVersion => UpdateService.CurrentVersion;
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(UpdateStatusText))]
        private UpdateCheckState _updateCheckState;
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(UpdateStatusText))]
        private string _latestVersion = "";
        [ObservableProperty] private bool _isUpdateAvailable;
        public string UpdateStatusText => UpdateCheckState switch
        {
            UpdateCheckState.Checking => LanguageHelper.GetString("Lang_Update_Checking"),
            UpdateCheckState.Current => string.Format(LanguageHelper.GetString("Lang_Update_Current"), CurrentVersion),
            UpdateCheckState.Available => string.Format(LanguageHelper.GetString("Lang_Update_Available"), LatestVersion),
            UpdateCheckState.Failed => LanguageHelper.GetString("Lang_Update_Failed"),
            UpdateCheckState.RateLimited => LanguageHelper.GetString("Lang_Update_RateLimited"),
            _ => string.Format(LanguageHelper.GetString("Lang_Update_NotChecked"), CurrentVersion)
        };

        [ObservableProperty] private bool _isOverlayLocked = false;
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(HasOverflowUsers))]
        [NotifyPropertyChangedFor(nameof(OverflowUsersText))]
        private int _overflowUserCount;
        public bool HasOverflowUsers => OverflowUserCount > 0;
        public string OverflowUsersText => OverflowUserCount > 0
            ? string.Format(LanguageHelper.GetString("Lang_Overlay_MoreMembers"), OverflowUserCount)
            : string.Empty;
        public bool IsHorizontalAvatarLayout =>
            Config.AvatarDisplayMode == AvatarMode.AvatarOnly && Config.HorizontalAvatarOnly;
        public string MaxVisibleUsersLabel => Config.MaxVisibleUsers <= 0
            ? LanguageHelper.GetString("Lang_MaxUsers_Unlimited")
            : Config.MaxVisibleUsers.ToString();
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(GlobalHotkeysStatusText))]
        private bool _globalHotkeysUnavailable;
        public string GlobalHotkeysStatusText => !Config.EnableGlobalHotkeys
            ? string.Empty
            : LanguageHelper.GetString(GlobalHotkeysUnavailable ? "Lang_Hotkeys_Conflict" : "Lang_Hotkeys_Active");
        
        // 连接状态文本
        [ObservableProperty] private string _connectionStatus = "Connecting...";
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(PortDetectionStatusText))]
        private bool _isConnected = false;
        [ObservableProperty] private Ts6Server? _selectedServer;

        public MainViewModel() : this(ConfigService.Load(), null)
        {
        }

        internal MainViewModel(AppConfig config, ITs6Connection? service, bool startService = true, UpdateService? updateService = null)
        {
            Config = config;
            Config.PropertyChanged += NameFontConfigChanged;
            Config.PropertyChanged += DisplayConfigChanged;
            LanguageHelper.SetLanguage(Config.Language); 
            if (Config.Language != LanguageHelper.CurrentLanguage) Config.Language = LanguageHelper.CurrentLanguage;
            IsOverlayLocked = Config.IsLocked;
            _updateService = updateService ?? new UpdateService();
            LanguageHelper.LanguageChanged += OnLanguageChanged;

            _tsService = service ?? new Ts6ConnectionManager(new WindowsTs6PortDiscovery(),
                endpoint => new Ts6Service(endpoint, true, false), Config.AutoDetectRemoteAppPort, Config.RemoteAppPort,
                dispatch: DispatchOnUi, inspectReservation: new WindowsPortReservations().InspectAsync);
            _connectionManager = _tsService as Ts6ConnectionManager;
            if (_connectionManager != null)
            {
                _portState = _connectionManager.State;
                _connectionManager.OnPortStateChanged += state => DispatchOnUi(() => ApplyPortState(state));
                _connectionManager.OnEndpointVerified += endpoint => DispatchOnUi(() => RememberEndpoint(endpoint));
                Config.PropertyChanged += ConnectionConfigChanged;
            }
            
            _tsService.OnConnectionStateChanged += async (isConnected) =>
            {
                try
                {
                    if (isConnected)
                    {
                        DispatchOnUi(() =>
                        {
                            IsConnected = true;
                            ConnectionStatus = "";
                        });
                        return;
                    }

                    DispatchOnUi(() =>
                    {
                        CancelManualRefresh();
                        IsConnected = false;
                    });
                    await Task.Delay(500, _updateLifetime.Token);

                    DispatchOnUi(() =>
                    {
                        if (_isDisposed || IsConnected) return;

                        ConnectionStatus = _connectionManager == null
                            ? LanguageHelper.GetString("Lang_Status_RemoteUnavailable") : PortDetectionStatusText;
                        Users.Clear();
                        Servers.Clear();
                        _currentConnectionId = 0;
                        _currentChannelId = "";
                        _isUpdatingServerSelection = true;
                        SelectedServer = null;
                        _isUpdatingServerSelection = false;
                    });
                }
                catch (OperationCanceledException) when (_isDisposed) { }
                catch (ObjectDisposedException) when (_isDisposed) { }
                catch (Exception ex)
                {
                    AppLogger.Error("Failed to handle TS6 connection state change.", ex);
                }
            };

            _tsService.OnServersUpdated += servers => DispatchOnUi(() => UpdateServers(servers));

            // Local movement/avatar updates are not evidence that a refresh replied.
            _tsService.OnSnapshotReceived += () =>
                DispatchOnUi(() =>
                {
                    CancelManualRefresh();
                    ConnectionStatus = SelectedServer == null
                        ? LanguageHelper.GetString("Lang_Status_Waiting") : "";
                });

            _tsService.OnTalkStatusChanged += (connectionId, clientId, isTalking) =>
            {
                DispatchOnUi(() =>
                {
                    User? cachedUser = Servers.FirstOrDefault(server => server.ConnectionId == connectionId)?
                        .Users.FirstOrDefault(user => user.ClientId == clientId);
                    if (cachedUser != null) cachedUser.IsTalking = isTalking;

                    if (connectionId != _currentConnectionId) return;
                    User? visibleUser = Users.FirstOrDefault(user => user.ClientId == clientId);
                    if (visibleUser != null && !ReferenceEquals(visibleUser, cachedUser))
                        visibleUser.IsTalking = isTalking;

                    if (Config.PrioritizeSpeakers || Config.MaxVisibleUsers > 0)
                        RefreshVisibleUsersInPlace();
                });
            };

            _tsService.OnUserPropertiesChanged += (connectionId, clientId, inputMuted, outputMuted, away) =>
            {
                DispatchOnUi(() =>
                {
                    User? cachedUser = Servers.FirstOrDefault(server => server.ConnectionId == connectionId)?
                        .Users.FirstOrDefault(user => user.ClientId == clientId);
                    ApplyUserProperties(cachedUser, inputMuted, outputMuted, away);

                    if (connectionId != _currentConnectionId) return;
                    User? visibleUser = Users.FirstOrDefault(user => user.ClientId == clientId);
                    ApplyUserProperties(visibleUser, inputMuted, outputMuted, away);
                });
            };

            _tsService.OnServerMembershipChanged += (connectionId, clientId, clientName, joined) =>
            {
                DispatchOnUi(() =>
                {
                    if (connectionId != _currentConnectionId || !Config.EnableServerNotifications) return;
                    Ts6Server? server = Servers.FirstOrDefault(item => item.ConnectionId == connectionId);
                    if (server == null || clientId == server.MyClientId) return;

                    string name = string.IsNullOrWhiteSpace(clientName)
                        ? LanguageHelper.GetString("Lang_Notify_UnknownMember")
                        : clientName;
                    string key = joined ? "Lang_Notify_ServerJoined" : "Lang_Notify_ServerLeft";
                    ShowNotification(string.Format(LanguageHelper.GetString(key), name),
                        joined ? "#4FCD8E" : "#ED6A72", joined ? "●" : "○");
                });
            };

            _tsService.OnClientMoved += (connectionId, clientId, newCh, oldCh, clientName) =>
            {
                DispatchOnUi(() =>
                {
                    if (connectionId != _currentConnectionId) return;

                    Ts6Server? server = Servers.FirstOrDefault(item => item.ConnectionId == connectionId);
                    User? cachedUser = server?.Users.FirstOrDefault(user => user.ClientId == clientId);
                    if (cachedUser != null) cachedUser.ChannelId = newCh;

                    if (server != null && clientId == server.MyClientId)
                    {
                        server.MyChannelId = newCh;
                        _currentChannelId = newCh;
                        ShowSelectedServer();
                        return;
                    }

                    string name = clientName ?? cachedUser?.Name ??
                        LanguageHelper.GetString("Lang_Notify_UnknownMember");
                    bool cameFromOutsideServer = string.IsNullOrEmpty(oldCh) || oldCh == "0";
                    bool wentOutsideServer = string.IsNullOrEmpty(newCh) || newCh == "0";
                    if (cameFromOutsideServer || wentOutsideServer) return;
                    if (newCh == oldCh) return;

                    if (newCh == _currentChannelId)
                    {
                        RefreshVisibleUsersInPlace();
                        if (Config.EnableChannelNotifications)
                            ShowNotification(string.Format(LanguageHelper.GetString("Lang_Notify_ChannelJoined"), name),
                                "#4FCD8E", "↳");
                    }
                    else if (oldCh == _currentChannelId)
                    {
                        RefreshVisibleUsersInPlace();
                        if (Config.EnableChannelNotifications)
                            ShowNotification(string.Format(LanguageHelper.GetString("Lang_Notify_ChannelLeft"), name),
                                "#ED6A72", "↰");
                    }
                });
            };

            if (startService)
            {
                _ = _tsService.StartAsync();
                if (Config.CheckUpdatesOnStartup) _ = CheckForUpdatesCommand.ExecuteAsync(null);
            }
        }

        private void OnLanguageChanged()
        {
            OnPropertyChanged(nameof(UpdateStatusText));
            OnPropertyChanged(nameof(PortDetectionStatusText));
            OnPropertyChanged(nameof(OverflowUsersText));
            OnPropertyChanged(nameof(MaxVisibleUsersLabel));
            OnPropertyChanged(nameof(GlobalHotkeysStatusText));
            if (!IsConnected && _connectionManager != null) ConnectionStatus = PortDetectionStatusText;
        }

        private void DisplayConfigChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs args)
        {
            if (_isDisposed) return;
            switch (args.PropertyName)
            {
                case nameof(AppConfig.PrioritizeSpeakers):
                    RefreshVisibleUsersInPlace();
                    break;
                case nameof(AppConfig.MaxVisibleUsers):
                    OnPropertyChanged(nameof(MaxVisibleUsersLabel));
                    RefreshVisibleUsersInPlace();
                    break;
                case nameof(AppConfig.AvatarDisplayMode):
                case nameof(AppConfig.HorizontalAvatarOnly):
                    OnPropertyChanged(nameof(IsHorizontalAvatarLayout));
                    break;
                case nameof(AppConfig.EnableGlobalHotkeys):
                    if (!Config.EnableGlobalHotkeys) GlobalHotkeysUnavailable = false;
                    OnPropertyChanged(nameof(GlobalHotkeysStatusText));
                    break;
            }
        }

        [RelayCommand]
        private async Task CheckForUpdatesAsync()
        {
            if (_isDisposed || UpdateCheckState == UpdateCheckState.Checking) return;
            UpdateCheckState = UpdateCheckState.Checking;
            IsUpdateAvailable = false;
            _latestRelease = null;
            try
            {
                using var timeout = CancellationTokenSource.CreateLinkedTokenSource(_updateLifetime.Token);
                timeout.CancelAfter(TimeSpan.FromSeconds(12));
                ReleaseInfo release = await _updateService.GetLatestAsync(timeout.Token);
                if (_isDisposed) return;
                _latestRelease = release;
                LatestVersion = release.Tag;
                IsUpdateAvailable = UpdateService.IsNewer(release.Version, Version.Parse(CurrentVersion));
                UpdateCheckState = IsUpdateAvailable ? UpdateCheckState.Available : UpdateCheckState.Current;
                AppLogger.Info($"GitHub update check completed. Current: {CurrentVersion}; latest: {release.Tag}.");
            }
            catch (OperationCanceledException) when (_isDisposed) { }
            catch (Exception ex)
            {
                if (_isDisposed) return;
                UpdateCheckState = ex is System.Net.Http.HttpRequestException
                    { StatusCode: System.Net.HttpStatusCode.Forbidden or System.Net.HttpStatusCode.TooManyRequests }
                    ? UpdateCheckState.RateLimited : UpdateCheckState.Failed;
                AppLogger.Error("GitHub update check failed.", ex);
            }
        }

        [RelayCommand]
        private void OpenUpdate()
        {
            if (!IsUpdateAvailable || _latestRelease == null) return;
            try
            {
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                {
                    FileName = (_latestRelease.DownloadUri ?? _latestRelease.PageUri).AbsoluteUri,
                    UseShellExecute = true
                });
            }
            catch (Exception ex)
            {
                UpdateCheckState = UpdateCheckState.Failed;
                AppLogger.Error("Failed to open the GitHub update download.", ex);
            }
        }

        partial void OnSelectedServerChanged(Ts6Server? value)
        {
            if (_isUpdatingServerSelection) return;

            if (value != null)
            {
                Config.SelectedServerUniqueIdentifier = value.UniqueIdentifier;
            }

            ShowSelectedServer();
        }

        private void UpdateServers(IReadOnlyList<Ts6Server> servers)
        {
            Servers.Clear();
            foreach (Ts6Server server in servers.OrderBy(server => server.Name))
            {
                Servers.Add(server);
            }

            Ts6Server? selected = Servers.FirstOrDefault(server =>
                server.UniqueIdentifier == Config.SelectedServerUniqueIdentifier);
            selected ??= Servers.FirstOrDefault();

            _isUpdatingServerSelection = true;
            SelectedServer = selected;
            _isUpdatingServerSelection = false;

            if (selected != null && string.IsNullOrEmpty(Config.SelectedServerUniqueIdentifier))
            {
                Config.SelectedServerUniqueIdentifier = selected.UniqueIdentifier;
            }

            ShowSelectedServer();
        }

        private void ShowSelectedServer()
        {
            _currentConnectionId = SelectedServer?.ConnectionId ?? 0;
            _currentChannelId = SelectedServer?.MyChannelId ?? "";

            if (SelectedServer == null)
            {
                Users.Clear();
                OverflowUserCount = 0;
                if (_manualRefreshCancellation == null)
                    ConnectionStatus = LanguageHelper.GetString("Lang_Status_Waiting");
                return;
            }

            if (_manualRefreshCancellation == null) ConnectionStatus = "";
            RefreshVisibleUsersInPlace(resetList: true);
        }

        private void RefreshVisibleUsersInPlace(bool resetList = false)
        {
            if (SelectedServer == null)
            {
                Users.Clear();
                OverflowUserCount = 0;
                return;
            }

            var channelUsers = SelectedServer.Users
                .Where(user => user.ChannelId == _currentChannelId)
                .ToList();

            List<User> ordered = OrderChannelUsers(channelUsers, Config.PrioritizeSpeakers, Config.MaxVisibleUsers, out int overflow);
            OverflowUserCount = overflow;

            if (resetList)
            {
                Users.Clear();
                foreach (User user in ordered) Users.Add(user);
                return;
            }

            // Preserve existing User instances/containers in-place so active WPF animations never restart.
            for (int i = Users.Count - 1; i >= 0; i--)
            {
                if (!ordered.Contains(Users[i])) Users.RemoveAt(i);
            }
            for (int targetIndex = 0; targetIndex < ordered.Count; targetIndex++)
            {
                User targetUser = ordered[targetIndex];
                int currentIndex = Users.IndexOf(targetUser);
                if (currentIndex < 0) Users.Insert(targetIndex, targetUser);
                else if (currentIndex != targetIndex) Users.Move(currentIndex, targetIndex);
            }
        }

        internal static List<User> OrderChannelUsers(
            IReadOnlyList<User> channelUsers,
            bool prioritizeSpeakers,
            int maxVisibleUsers,
            out int overflowCount)
        {
            List<User> sorted;
            if (prioritizeSpeakers)
            {
                sorted = channelUsers
                    .OrderByDescending(user => user.IsTalking)
                    .ThenByDescending(user => user.LastTalkTime)
                    .ThenBy(user => user.Name, StringComparer.CurrentCultureIgnoreCase)
                    .ToList();
            }
            else
            {
                sorted = channelUsers
                    .OrderBy(user => user.Name, StringComparer.CurrentCultureIgnoreCase)
                    .ToList();
            }

            if (maxVisibleUsers <= 0 || sorted.Count <= maxVisibleUsers)
            {
                overflowCount = 0;
                return sorted;
            }

            overflowCount = sorted.Count - maxVisibleUsers;
            if (prioritizeSpeakers)
                return sorted.Take(maxVisibleUsers).ToList();

            // Even in alphabetical mode, ensure currently speaking users remain visible inside the cap.
            var talking = sorted.Where(user => user.IsTalking).Take(maxVisibleUsers).ToList();
            int remainingSlots = maxVisibleUsers - talking.Count;
            if (remainingSlots > 0)
                talking.AddRange(sorted.Where(user => !user.IsTalking).Take(remainingSlots));
            return talking.OrderBy(user => user.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
        }

        public void ApplyConfiguredServerSelection()
        {
            Ts6Server? selected = Servers.FirstOrDefault(server =>
                server.UniqueIdentifier == Config.SelectedServerUniqueIdentifier);
            selected ??= Servers.FirstOrDefault();

            _isUpdatingServerSelection = true;
            SelectedServer = selected;
            _isUpdatingServerSelection = false;

            if (selected != null && string.IsNullOrEmpty(Config.SelectedServerUniqueIdentifier))
            {
                Config.SelectedServerUniqueIdentifier = selected.UniqueIdentifier;
            }

            ShowSelectedServer();
        }

        // Refresh has its own lifetime; cache publications are not acknowledgements.
        public void RefreshData()
        {
            if (_isDisposed) return;
            CancelManualRefresh();
            if (!IsConnected)
            {
                if (_connectionManager != null)
                    _ = _connectionManager.DetectNowAsync(restartSession: true);
                else
                    ConnectionStatus = LanguageHelper.GetString("Lang_Status_RemoteUnavailable");
                return;
            }

            ConnectionStatus = LanguageHelper.GetString("Lang_Status_Refreshing");
            var cancellation = new CancellationTokenSource();
            _manualRefreshCancellation = cancellation;
            _ = RefreshWithTimeoutAsync(cancellation);
        }

        private async Task RefreshWithTimeoutAsync(CancellationTokenSource cancellation)
        {
            try
            {
                AppLogger.Info("Manual TS6 refresh requested.");
                if (_tsService.SendAuth())
                {
                    await Task.Delay(3000, cancellation.Token);
                    AppLogger.Info("TS6 refresh has not replied; retrying once.");
                    if (_tsService.SendAuth())
                        await Task.Delay(3000, cancellation.Token);
                }

                if (!ReferenceEquals(_manualRefreshCancellation, cancellation) || _isDisposed) return;
                _manualRefreshCancellation = null;
                if (_connectionManager != null)
                {
                    AppLogger.Warning("TS6 refresh received no snapshot; reconnecting to Remote Apps.");
                    await _connectionManager.DetectNowAsync(restartSession: true);
                    return;
                }

                ConnectionStatus = LanguageHelper.GetString("Lang_Status_RefreshTimeout");
                AppLogger.Warning("TS6 refresh failed or timed out. Check Remote App authorization and the configured port.");
            }
            catch (OperationCanceledException)
            {
                // A snapshot, disconnect, newer refresh, or shutdown ended this request.
            }
            finally
            {
                cancellation.Dispose();
            }
        }

        private void CancelManualRefresh()
        {
            CancellationTokenSource? previous = _manualRefreshCancellation;
            _manualRefreshCancellation = null;
            previous?.Cancel();
        }

        private const int MaxActiveNotifications = 4;

        internal void PushNotification(string msg, string color, string icon) => ShowNotification(msg, color, icon);

        private async void ShowNotification(string msg, string color, string icon)
        {
            if (_isDisposed || !Config.EnableNotifications) return;
            while (Notifications.Count >= MaxActiveNotifications)
                Notifications.RemoveAt(0);
            var note = new Notification { Message = msg, Color = color, Icon = icon };
            Notifications.Add(note);
            try
            {
                await Task.Delay(2780, _updateLifetime.Token);
                if (_isDisposed) return;
                note.IsClosing = true;
                await Task.Delay(220, _updateLifetime.Token);
                if (!_isDisposed && Notifications.Contains(note)) Notifications.Remove(note);
            }
            catch (OperationCanceledException) when (_isDisposed) { }
            catch (ObjectDisposedException) when (_isDisposed) { }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to expire overlay notification.", ex);
            }
        }

        private static void ApplyUserProperties(User? user, bool? inputMuted, bool? outputMuted, bool? away)
        {
            if (user == null) return;
            if (inputMuted.HasValue) user.IsInputMuted = inputMuted.Value;
            if (outputMuted.HasValue) user.IsOutputMuted = outputMuted.Value;
            if (away.HasValue) user.IsAway = away.Value;
        }

        [RelayCommand]
        private void ToggleLockState(Window? window)
        {
            IsOverlayLocked = !IsOverlayLocked;
            if (window == null) return;
            if (IsOverlayLocked) WindowHelper.EnableClickThrough(window);
            else WindowHelper.DisableClickThrough(window);
        }

        partial void OnIsOverlayLockedChanged(bool value)
        {
            Config.IsLocked = value;
        }
        
        public void SaveConfig() => ConfigService.Save(Config);

        public void Dispose()
        {
            if (_isDisposed) return;
            _isDisposed = true;
            LanguageHelper.LanguageChanged -= OnLanguageChanged;
            Config.PropertyChanged -= NameFontConfigChanged;
            Config.PropertyChanged -= DisplayConfigChanged;
            Config.PropertyChanged -= ConnectionConfigChanged;
            DetectRemoteAppCommand.NotifyCanExecuteChanged();
            _updateLifetime.Cancel();
            _updateLifetime.Dispose();
            CancelManualRefresh();
            _tsService.Dispose();
        }
    }
}
