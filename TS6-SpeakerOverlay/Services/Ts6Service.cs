using System;
using System.Linq;
using System.Net.WebSockets;
using System.Reactive.Disposables;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Reactive.Linq;
using System.Threading;
using System.Threading.Tasks;
using Websocket.Client;
using TS6_SpeakerOverlay.Models;
using System.Collections.Generic;

namespace TS6_SpeakerOverlay.Services
{
    public sealed class Ts6Service : ITs6Connection, ISessionGuardedTs6Connection
    {
        private const int DefaultPort = 5899;
        private readonly WebsocketClient _client;
        private readonly int _remoteAppPort;
        private readonly CompositeDisposable _subscriptions = new();
        private readonly object _refreshSync = new();
        private readonly object _stateSync = new();
        private List<Ts6Server> _cachedServers = new();
        // Events can arrive before an older auth snapshot. Retain their state for a
        // bounded interval, including after a confirming snapshot (responses may overlap).
        private readonly Dictionary<(int ConnectionId, int ClientId), (string ChannelId, DateTime Expires)> _recentMoves = new();
        private readonly Dictionary<(int ConnectionId, int ClientId), (bool IsTalking, DateTime Expires)> _recentTalkStates = new();
        private bool _hasAuthoritativeSnapshot;
        private string _savedApiKey = "";
        private readonly Action<string> _saveApiKey;
        private readonly bool _managedSession;
        private Action<Action>? _sessionGuard;
        private CancellationTokenSource? _refreshCancellation;
        private int _isDisposed;

        public event Action<List<Ts6Server>>? OnServersUpdated;
        public event Action? OnSnapshotReceived;
        public event Action<int, int, bool>? OnTalkStatusChanged;
        public event Action<int, int, bool?, bool?, bool?>? OnUserPropertiesChanged;
        public event Action<int, int, string, string, string?>? OnClientMoved;
        public event Action<int, int, string, bool>? OnServerMembershipChanged;
        public event Action<bool>? OnConnectionStateChanged;
        public event Action<int>? OnAuthenticationRejected;
        internal event Action? OnServerJoined;

        public Ts6Service(int port = DefaultPort) : this(port, true)
        {
        }

        internal Ts6Service(int port, bool loadApiKey) : this(new Ts6Endpoint("127.0.0.1", port is >= 1 and <= 65535 ? port : DefaultPort, 0), loadApiKey, true) { }

        internal Ts6Service(Ts6Endpoint endpoint, bool loadApiKey, bool autoReconnect, Action<string>? saveApiKey = null)
        {
            _saveApiKey = saveApiKey ?? ApiKeyStore.Save;
            _managedSession = !autoReconnect;
            if (loadApiKey) LoadApiKey();
            var factory = new Func<ClientWebSocket>(() =>
            {
                var socket = new ClientWebSocket();
                socket.Options.Proxy = null; // Remote Apps is strictly local.
                socket.Options.KeepAliveInterval = TimeSpan.FromSeconds(20);
                socket.Options.KeepAliveTimeout = TimeSpan.FromSeconds(10);
                return socket;
            });
            int selectedPort = endpoint.Port;
            _remoteAppPort = selectedPort;
            AppLogger.Info($"Connecting to the local TS6 Remote App on port {selectedPort}.");
            _client = new WebsocketClient(endpoint.ToUri(), factory);
            _client.IsReconnectionEnabled = autoReconnect;
            
            // No talking/movement events is normal. Detect broken transports
            // with WebSocket PING/PONG, not an application-message idle timer.
            _client.ReconnectTimeout = null;
            _client.ErrorReconnectTimeout = TimeSpan.FromSeconds(5);
            _client.LostReconnectTimeout = TimeSpan.FromSeconds(5);

            _subscriptions.Add(_client.ReconnectionHappened.Subscribe(info =>
            {
                AppLogger.Info($"TS6 WebSocket connected; port={_remoteAppPort}; type={info.Type}; sending authentication.");
                OnConnectionStateChanged?.Invoke(true); 
                SendAuth();
            }));

            _subscriptions.Add(_client.DisconnectionHappened.Subscribe(info =>
            {
                string context = $"TS6 WebSocket disconnected; port={_remoteAppPort}; type={info.Type}; closeStatus={info.CloseStatus?.ToString() ?? "none"}; retryDelay=5s.";
                if (info.Exception != null) AppLogger.Error(context, info.Exception);
                else AppLogger.Warning(context);
                lock (_stateSync)
                {
                    _cachedServers.Clear();
                    _recentMoves.Clear();
                    _recentTalkStates.Clear();
                    _hasAuthoritativeSnapshot = false;
                }
                OnConnectionStateChanged?.Invoke(false);
            }));

            _subscriptions.Add(_client.MessageReceived.Subscribe(msg => HandleMessage(msg.Text)));
        }

        public async Task StartAsync()
        {
            try
            {
                await _client.Start();
            }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to start the TS6 WebSocket client.", ex);
                OnConnectionStateChanged?.Invoke(false);
            }
        }

        private void LoadApiKey()
        {
            _savedApiKey = ApiKeyStore.Load();
        }

        void ISessionGuardedTs6Connection.SetSessionGuard(Action<Action> dispatchIfCurrent) => _sessionGuard = dispatchIfCurrent;

        private void ExecuteCurrentSession(Action action)
        {
            if (Volatile.Read(ref _isDisposed) != 0) return;
            if (_managedSession)
                _sessionGuard?.Invoke(() => { if (Volatile.Read(ref _isDisposed) == 0) action(); });
            else action();
        }

        public bool SendAuth()
        {
            bool sent = false;
            ExecuteCurrentSession(() => sent = SendAuthCore());
            return sent;
        }

        private bool SendAuthCore()
        {
            if (Volatile.Read(ref _isDisposed) != 0) return false;

            try
            {
                var auth = new AuthRequest();
                auth.Payload.Version = typeof(Ts6Service).Assembly.GetName().Version?.ToString(3) ?? "1.0.0";
                if (!string.IsNullOrEmpty(_savedApiKey)) auth.Payload.Content.ApiKey = _savedApiKey;
                return _client.Send(JsonSerializer.Serialize(auth));
            }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to send TS6 authentication.", ex);
                return false;
            }
        }

        private void HandleMessage(string? json)
            => ExecuteCurrentSession(() => HandleCurrentMessage(json));

        private void HandleCurrentMessage(string? json)
        {
            if (string.IsNullOrEmpty(json)) return;
            try 
            {
                var node = JsonNode.Parse(json);
                string? type = node?["type"]?.ToString();

                switch (type)
                {
                    case "auth": HandleAuthResponse(node); break;
                    case "connectStatusChanged": HandleConnectStatusChanged(node?["payload"]); break;
                    case "talkStatusChanged": HandleTalkStatus(node); break;
                    case "clientPropertiesUpdated": HandlePropertiesUpdated(node); break;
                    case "clientMoved": HandleClientMoved(node); break;
                }
            }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to process a TS6 message.", ex);
            }
        }

        private void HandleConnectStatusChanged(JsonNode? payload)
        {
            const int connectionDisconnected = 0;
            const int connectionEstablished = 4;
            int connectionId = GetInt(payload?["connectionId"]);
            if (connectionId <= 0) return;

            int status = GetInt(payload?["status"]);
            if (status == connectionDisconnected)
            {
                bool removed = false;
                lock (_stateSync)
                {
                    int removedCount = _cachedServers.RemoveAll(server => server.ConnectionId == connectionId);
                    if (removedCount > 0)
                    {
                        removed = true;
                        foreach (var key in _recentMoves.Keys.Where(k => k.ConnectionId == connectionId).ToArray())
                            _recentMoves.Remove(key);
                        foreach (var key in _recentTalkStates.Keys.Where(k => k.ConnectionId == connectionId).ToArray())
                            _recentTalkStates.Remove(key);
                    }
                }
                if (removed) PublishServerSnapshots();
                return;
            }

            if (status != connectionEstablished) return;

            lock (_stateSync)
            {
                if (!_hasAuthoritativeSnapshot || _cachedServers.Any(server =>
                    server.ConnectionId == connectionId && server.MyChannelId is not ("" or "0"))) return;
            }

            OnServerJoined?.Invoke();
        }

        private void HandleAuthResponse(JsonNode? node)
        {
            int statusCode = GetInt(node?["status"]?["code"]);
            if (statusCode != 0)
            {
                // Never log the raw auth payload, server message or API key.
                AppLogger.Warning($"TS6 authentication rejected; statusCode={statusCode}; port={_remoteAppPort}. Review Remote Apps authorization in TeamSpeak.");
                OnAuthenticationRejected?.Invoke(statusCode);
                return;
            }
            var payload = node?["payload"];
            if (payload == null) return;

            var newKey = payload["apiKey"]?.ToString();
            if (payload["connections"] is not JsonArray connections)
            {
                AppLogger.Warning("TS6 authentication response did not contain a server snapshot.");
                return;
            }
            if (connections.Count == 0)
            {
                SaveReturnedKey(newKey);
                AppLogger.Info("TS6 is not connected to any server.");
                ReplaceCachedServers(new List<Ts6Server>());
                OnSnapshotReceived?.Invoke();
                return;
            }

            var servers = new List<Ts6Server>();
            foreach (var connection in connections)
            {
                if (connection == null) continue;

                int connectionId = GetInt(connection["id"]);
                int myClientId = GetInt(connection["clientId"]);
                var serverProperties = connection["properties"];
                string uniqueIdentifier = serverProperties?["uniqueIdentifier"]?.ToString() ?? $"connection:{connectionId}";
                string name = serverProperties?["name"]?.ToString() ?? $"Server {connectionId}";
                var users = new List<User>();
                string myChannelId = "";

                if (connection["clientInfos"] is JsonArray clientInfos)
                {
                    foreach (var client in clientInfos)
                    {
                        if (client == null) continue;

                        int clientId = GetInt(client["id"]);
                        var clientProperties = client["properties"];
                        string channelId = client["channelId"]?.ToString() ?? "";
                        if (clientId == myClientId) myChannelId = channelId;

                        string clientUniqueIdentifier = clientProperties?["uniqueIdentifier"]?.ToString() ?? "";
                        string avatarHash = clientProperties?["flagAvatar"]?.ToString() ?? "";

                        users.Add(new User
                        {
                            ClientId = clientId,
                            Name = clientProperties?["nickname"]?.ToString() ?? "Unknown",
                            ChannelId = channelId,
                            ClientUniqueIdentifier = clientUniqueIdentifier,
                            ServerAvatarPath = Ts6AvatarCache.ResolveServerAvatarPath(
                                uniqueIdentifier,
                                clientUniqueIdentifier,
                                avatarHash),
                            IsTalking = GetBool(clientProperties?["flagTalking"]),
                            IsInputMuted = GetBool(clientProperties?["inputMuted"]),
                            IsOutputMuted = GetBool(clientProperties?["outputMuted"]),
                            IsAway = GetBool(clientProperties?["away"])
                        });
                    }
                }

                servers.Add(new Ts6Server
                {
                    ConnectionId = connectionId,
                    UniqueIdentifier = uniqueIdentifier,
                    Name = name,
                    MyClientId = myClientId,
                    MyChannelId = myChannelId,
                    Users = users
                });
            }

            SaveReturnedKey(newKey);
            ReplaceCachedServers(servers);
            OnSnapshotReceived?.Invoke();
        }

        private void SaveReturnedKey(string? key) => ExecuteCurrentSession(() =>
        {
            if (string.IsNullOrEmpty(key) || key == _savedApiKey) return;
            _savedApiKey = key;
            _saveApiKey(key);
        });

        private void HandleClientMoved(JsonNode? node)
        {
            var payload = node?["payload"];
            if (payload == null) return;

            int clientId = GetInt(payload["clientId"]);
            string newCh = payload["newChannelId"]?.ToString() ?? "";
            string oldCh = payload["oldChannelId"]?.ToString() ?? "";
            bool oldChannelProvided = payload["oldChannelId"] != null;
            int connectionId = ResolveConnectionId(node, payload, clientId, oldCh, newCh);

            string? clientName;
            bool cacheChanged = false;
            bool? membershipJoined = null;
            lock (_stateSync)
            {
                Ts6Server? server = _cachedServers.FirstOrDefault(item => item.ConnectionId == connectionId);
                User? movedUser = server?.Users.FirstOrDefault(user => user.ClientId == clientId);
                clientName = movedUser?.Name ?? GetMovedClientName(payload);

                if (!oldChannelProvided && movedUser != null)
                    oldCh = movedUser.ChannelId;

                if (movedUser != null)
                {
                    if (string.IsNullOrEmpty(newCh) || newCh == "0")
                    {
                        server!.Users.Remove(movedUser);
                        membershipJoined = false;
                    }
                    else
                        movedUser.ChannelId = newCh;
                    cacheChanged = true;
                }
                else if (server != null && clientId != 0 && !string.IsNullOrEmpty(newCh) && newCh != "0")
                {
                    // A newly connected client is not present in the previous auth snapshot.
                    // Show them immediately, then replace the temporary details on refresh.
                    var clientProperties = payload["properties"] ?? payload["clientInfo"]?["properties"];
                    string clientUniqueIdentifier = clientProperties?["uniqueIdentifier"]?.ToString() ?? string.Empty;
                    movedUser = new User
                    {
                        ClientId = clientId,
                        ChannelId = newCh,
                        Name = clientName ?? FormatFallbackMemberName(clientId),
                        ClientUniqueIdentifier = clientUniqueIdentifier,
                        ServerAvatarPath = Ts6AvatarCache.ResolveServerAvatarPath(
                            server.UniqueIdentifier,
                            clientUniqueIdentifier,
                            clientProperties?["flagAvatar"]?.ToString() ?? string.Empty)
                    };
                    server.Users.Add(movedUser);
                    cacheChanged = true;
                    if (string.IsNullOrEmpty(oldCh) || oldCh == "0") membershipJoined = true;
                }

                if (server != null && clientId != 0)
                {
                    _recentMoves[(connectionId, clientId)] = (newCh, DateTime.UtcNow.AddSeconds(5));
                    if (string.IsNullOrEmpty(newCh) || newCh == "0")
                        _recentTalkStates.Remove((connectionId, clientId));
                }

                if (server != null && clientId == server.MyClientId)
                {
                    server.MyChannelId = newCh;
                    cacheChanged = true;
                }
            }

            if (cacheChanged) PublishServerSnapshots();

            if (membershipJoined.HasValue && connectionId != 0 && clientId != 0)
                OnServerMembershipChanged?.Invoke(connectionId, clientId,
                    clientName ?? FormatFallbackMemberName(clientId), membershipJoined.Value);

            if (connectionId != 0)
            {
                OnClientMoved?.Invoke(connectionId, clientId, newCh, oldCh, clientName);
            }

            ScheduleRefresh();
        }

        private void HandleTalkStatus(JsonNode? node)
        {
            var payload = node?["payload"];
            int clientId = GetInt(payload?["clientId"]);
            int connectionId = ResolveConnectionId(node, payload, clientId);
            int status = GetInt(payload?["status"]);
            bool isTalking = status == 1;

            lock (_stateSync)
            {
                User? user = _cachedServers
                    .FirstOrDefault(server => server.ConnectionId == connectionId)?
                    .Users.FirstOrDefault(item => item.ClientId == clientId);
                if (user != null) user.IsTalking = isTalking;
                if (connectionId != 0 && clientId != 0)
                    _recentTalkStates[(connectionId, clientId)] = (isTalking, DateTime.UtcNow.AddSeconds(1));
            }

            if (connectionId != 0) OnTalkStatusChanged?.Invoke(connectionId, clientId, isTalking);
        }

        private void HandlePropertiesUpdated(JsonNode? node)
        {
            var payload = node?["payload"];
            int clientId = GetInt(payload?["clientId"]);
            int connectionId = ResolveConnectionId(node, payload, clientId);
            var props = payload?["properties"];

            if (props != null && clientId != 0)
            {
                bool? inputMuted = TryGetBool(props["inputMuted"], out bool parsedInputMuted) ? parsedInputMuted : null;
                bool? outputMuted = TryGetBool(props["outputMuted"], out bool parsedOutputMuted) ? parsedOutputMuted : null;
                bool? away = TryGetBool(props["away"], out bool parsedAway) ? parsedAway : null;
                bool avatarChanged = props["flagAvatar"] != null;

                if (inputMuted.HasValue || outputMuted.HasValue || away.HasValue || avatarChanged)
                {
                    lock (_stateSync)
                    {
                        Ts6Server? server = _cachedServers
                            .FirstOrDefault(item => item.ConnectionId == connectionId);
                        User? user = server?.Users.FirstOrDefault(item => item.ClientId == clientId);
                        if (user != null)
                        {
                            if (inputMuted.HasValue) user.IsInputMuted = inputMuted.Value;
                            if (outputMuted.HasValue) user.IsOutputMuted = outputMuted.Value;
                            if (away.HasValue) user.IsAway = away.Value;
                            if (avatarChanged && server != null)
                            {
                                user.ServerAvatarPath = Ts6AvatarCache.ResolveServerAvatarPath(
                                    server.UniqueIdentifier,
                                    user.ClientUniqueIdentifier,
                                    props["flagAvatar"]?.ToString() ?? "");
                            }
                        }
                    }

                    if (connectionId != 0)
                    {
                        OnUserPropertiesChanged?.Invoke(connectionId, clientId, inputMuted, outputMuted, away);
                    }

                    if (avatarChanged) PublishServerSnapshots();
                }
            }
        }

        private int ResolveConnectionId(JsonNode? node, JsonNode? payload, int clientId,
            string? previousChannelId = null, string? destinationChannelId = null)
        {
            int explicitId = GetInt(payload?["connectionId"]);
            if (explicitId == 0) explicitId = GetInt(payload?["serverConnectionHandlerId"]);
            if (explicitId == 0) explicitId = GetInt(payload?["connection"]);
            if (explicitId == 0) explicitId = GetInt(node?["connectionId"]);

            lock (_stateSync)
            {
                if (explicitId != 0 && _cachedServers.Any(server => server.ConnectionId == explicitId))
                {
                    return explicitId;
                }

                Ts6Server[] matches = _cachedServers
                    .Where(server => server.Users.Any(user => user.ClientId == clientId))
                    .ToArray();

                if (!string.IsNullOrEmpty(previousChannelId) && matches.Length > 1)
                {
                    Ts6Server[] channelMatches = matches
                        .Where(server => server.Users.Any(user =>
                            user.ClientId == clientId && user.ChannelId == previousChannelId))
                        .ToArray();
                    if (channelMatches.Length == 1) return channelMatches[0].ConnectionId;
                }

                if (matches.Length == 0)
                {
                    // The event may arrive before the new client appears in an auth snapshot.
                    if (_cachedServers.Count == 1) return _cachedServers[0].ConnectionId;

                    if (!string.IsNullOrEmpty(destinationChannelId))
                    {
                        Ts6Server[] destinationMatches = _cachedServers
                            .Where(server => server.MyChannelId == destinationChannelId)
                            .ToArray();
                        if (destinationMatches.Length == 1) return destinationMatches[0].ConnectionId;
                    }
                }

                return matches.Length == 1 ? matches[0].ConnectionId : 0;
            }
        }

        private static string FormatFallbackMemberName(int clientId)
        {
            string format = Helpers.LanguageHelper.GetString("Lang_Notify_MemberFallback");
            return format == "Lang_Notify_MemberFallback" ? $"Member #{clientId}" : string.Format(format, clientId);
        }

        private static string? GetMovedClientName(JsonNode payload)
        {
            string? name = payload["clientName"]?.ToString()
                ?? payload["nickname"]?.ToString()
                ?? payload["clientInfo"]?["properties"]?["nickname"]?.ToString()
                ?? payload["properties"]?["nickname"]?.ToString();
            return string.IsNullOrWhiteSpace(name) ? null : name;
        }

        private void ReplaceCachedServers(List<Ts6Server> servers)
        {
            var membershipChanges = new List<(int ConnectionId, int ClientId, string Name, bool Joined)>();
            lock (_stateSync)
            {
                DateTime now = DateTime.UtcNow;
                foreach (var pending in _recentMoves.ToArray())
                {
                    if (pending.Value.Expires <= now)
                    {
                        _recentMoves.Remove(pending.Key);
                        continue;
                    }

                    Ts6Server? refreshedServer = servers.FirstOrDefault(server =>
                        server.ConnectionId == pending.Key.ConnectionId);
                    if (refreshedServer == null) continue;

                    User? refreshedUser = refreshedServer.Users.FirstOrDefault(user =>
                        user.ClientId == pending.Key.ClientId);
                    string channelId = pending.Value.ChannelId;
                    if (string.IsNullOrEmpty(channelId) || channelId == "0")
                    {
                        if (refreshedUser != null) refreshedServer.Users.Remove(refreshedUser);
                    }
                    else
                    {
                        if (refreshedUser == null)
                        {
                            User? provisional = _cachedServers
                                .FirstOrDefault(server => server.ConnectionId == pending.Key.ConnectionId)?
                                .Users.FirstOrDefault(user => user.ClientId == pending.Key.ClientId);
                            if (provisional != null)
                            {
                                refreshedUser = CloneUser(provisional);
                                refreshedServer.Users.Add(refreshedUser);
                            }
                        }
                        if (refreshedUser != null) refreshedUser.ChannelId = channelId;
                    }
                    if (pending.Key.ClientId == refreshedServer.MyClientId)
                        refreshedServer.MyChannelId = channelId;
                }

                foreach (var pending in _recentTalkStates.ToArray())
                {
                    if (pending.Value.Expires <= now)
                    {
                        _recentTalkStates.Remove(pending.Key);
                        continue;
                    }

                    User? refreshedUser = servers.FirstOrDefault(server =>
                        server.ConnectionId == pending.Key.ConnectionId)?.Users.FirstOrDefault(user =>
                            user.ClientId == pending.Key.ClientId);
                    if (refreshedUser != null) refreshedUser.IsTalking = pending.Value.IsTalking;
                }

                if (_hasAuthoritativeSnapshot)
                {
                    foreach (Ts6Server previous in _cachedServers)
                    {
                        Ts6Server? refreshed = servers.FirstOrDefault(server =>
                            server.ConnectionId == previous.ConnectionId);
                        if (refreshed == null) continue;

                        foreach (User joined in refreshed.Users.Where(user =>
                            previous.Users.All(oldUser => oldUser.ClientId != user.ClientId)))
                        {
                            membershipChanges.Add((refreshed.ConnectionId, joined.ClientId, joined.Name, true));
                        }

                        foreach (User departed in previous.Users.Where(user =>
                            refreshed.Users.All(newUser => newUser.ClientId != user.ClientId)))
                        {
                            membershipChanges.Add((previous.ConnectionId, departed.ClientId, departed.Name, false));
                        }
                    }
                }

                if (servers.Count == 0)
                {
                    _recentMoves.Clear();
                    _recentTalkStates.Clear();
                }
                _cachedServers = servers.Select(CloneServer).ToList();
                _hasAuthoritativeSnapshot = true;
            }

            PublishServerSnapshots();
            foreach (var change in membershipChanges)
                OnServerMembershipChanged?.Invoke(change.ConnectionId, change.ClientId,
                    change.Name, change.Joined);
        }

        private void PublishServerSnapshots()
        {
            List<Ts6Server> snapshot;
            lock (_stateSync)
            {
                snapshot = _cachedServers.Select(CloneServer).ToList();
            }

            OnServersUpdated?.Invoke(snapshot);
        }

        private static Ts6Server CloneServer(Ts6Server server) => new()
        {
            ConnectionId = server.ConnectionId,
            UniqueIdentifier = server.UniqueIdentifier,
            Name = server.Name,
            MyClientId = server.MyClientId,
            MyChannelId = server.MyChannelId,
            Users = server.Users.Select(CloneUser).ToList()
        };

        private static User CloneUser(User user) => new()
        {
            ClientId = user.ClientId,
            Name = user.Name,
            ChannelId = user.ChannelId,
            ClientUniqueIdentifier = user.ClientUniqueIdentifier,
            ServerAvatarPath = user.ServerAvatarPath,
            IsTalking = user.IsTalking,
            IsInputMuted = user.IsInputMuted,
            IsOutputMuted = user.IsOutputMuted,
            IsAway = user.IsAway,
            LastTalkTime = user.LastTalkTime
        };

        private static int GetInt(JsonNode? value)
        {
            return int.TryParse(value?.ToString(), out int result) ? result : 0;
        }

        internal static bool TryGetBool(JsonNode? value, out bool result)
        {
            result = false;
            if (value is not JsonValue jsonValue) return false;
            if (jsonValue.TryGetValue(out bool boolValue)) { result = boolValue; return true; }
            if (jsonValue.TryGetValue(out int intValue)) { result = intValue != 0; return true; }
            if (jsonValue.TryGetValue(out string? text))
            {
                if (bool.TryParse(text, out bool parsedBool)) { result = parsedBool; return true; }
                if (int.TryParse(text, out int parsedInt)) { result = parsedInt != 0; return true; }
            }
            return false;
        }

        private static bool GetBool(JsonNode? value) => TryGetBool(value, out bool result) && result;

        private void ScheduleRefresh()
        {
            if (Volatile.Read(ref _isDisposed) != 0) return;

            var current = new CancellationTokenSource();
            CancellationTokenSource? previous;
            lock (_refreshSync)
            {
                previous = _refreshCancellation;
                _refreshCancellation = current;
                previous?.Cancel();
            }

            _ = RefreshAfterDelayAsync(current);
        }

        private async Task RefreshAfterDelayAsync(CancellationTokenSource cancellation)
        {
            try
            {
                // Retry all moves, not only joins; finish after the event guard expires
                // so an authoritative snapshot can also repair a missed subsequent event.
                int[] delays = [50, 350, 900, 2000, 2200];
                foreach (int delay in delays)
                {
                    await Task.Delay(delay, cancellation.Token);
                    SendAuth();
                }
            }
            catch (OperationCanceledException)
            {
                // A newer movement event replaced this refresh.
            }
            finally
            {
                lock (_refreshSync)
                {
                    if (ReferenceEquals(_refreshCancellation, cancellation))
                    {
                        _refreshCancellation = null;
                    }
                }

                cancellation.Dispose();
            }
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _isDisposed, 1) != 0) return;

            CancellationTokenSource? refreshCancellation;
            lock (_refreshSync)
            {
                refreshCancellation = _refreshCancellation;
                _refreshCancellation = null;
                refreshCancellation?.Cancel();
            }

            _subscriptions.Dispose();
            _client.Dispose();
        }
    }
}
