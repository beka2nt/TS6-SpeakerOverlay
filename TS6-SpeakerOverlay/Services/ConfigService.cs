using System;
using System.IO;
using System.Text.Json;
using System.ComponentModel;
using System.Threading;
using TS6_SpeakerOverlay.Models;

namespace TS6_SpeakerOverlay.Services
{
    internal sealed class DebouncedSaver : IDisposable
    {
        private readonly object _sync = new();
        private readonly Action _save;
        private readonly TimeSpan _delay;
        private readonly System.Threading.Timer _timer;
        private bool _pending;
        private bool _disposed;

        internal DebouncedSaver(Action save, TimeSpan delay)
        {
            _save = save;
            _delay = delay;
            _timer = new System.Threading.Timer(OnTimer, null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        }

        internal void Schedule()
        {
            lock (_sync)
            {
                if (_disposed) return;
                _pending = true;
                _timer.Change(_delay, Timeout.InfiniteTimeSpan);
            }
        }

        internal void CancelPending()
        {
            lock (_sync)
            {
                if (_disposed) return;
                _pending = false;
                _timer.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
            }
        }

        internal void Flush()
        {
            bool shouldSave;
            lock (_sync)
            {
                if (_disposed) return;
                shouldSave = _pending;
                _pending = false;
                _timer.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
            }
            if (shouldSave) _save();
        }

        private void OnTimer(object? state)
        {
            bool shouldSave;
            lock (_sync)
            {
                if (_disposed || !_pending) return;
                _pending = false;
                shouldSave = true;
            }
            if (shouldSave) _save();
        }

        public void Dispose()
        {
            lock (_sync)
            {
                if (_disposed) return;
                _disposed = true;
                _pending = false;
            }
            _timer.Dispose();
        }
    }

    public static class ConfigService
    {
        private const string ConfigFileName = "config.json";
        private static readonly object SaveSync = new();
        private static readonly JsonSerializerOptions SerializerOptions = new() { WriteIndented = true };
        private static readonly DebouncedSaver AutoSaver = new(FlushScheduledSave, TimeSpan.FromMilliseconds(250));
        private static AppConfig? _currentConfig;

        public static AppConfig Load()
        {
            if (_currentConfig != null) return _currentConfig;

            AppConfig config;
            string configPath;
            try
            {
                configPath = AppDataPaths.GetFilePath(ConfigFileName);
                AppDataPaths.MigrateLegacyFile(ConfigFileName, configPath);
            }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to initialize the configuration directory.", ex);
                configPath = Path.Combine(AppContext.BaseDirectory, ConfigFileName);
            }

            if (!File.Exists(configPath))
            {
                config = new AppConfig();
            }
            else
            {
                try
                {
                    string json = File.ReadAllText(configPath);
                    config = JsonSerializer.Deserialize<AppConfig>(json) ?? new AppConfig();
                }
                catch (Exception ex)
                {
                    AppLogger.Error("Failed to load the configuration. Defaults will be used.", ex);
                    config = new AppConfig();
                }
            }

            _currentConfig = config;
            config.PropertyChanged += Config_PropertyChanged;
            return config;
        }

        private static void Config_PropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (_currentConfig != null) AutoSaver.Schedule();
        }

        private static void FlushScheduledSave()
        {
            AppConfig? config = _currentConfig;
            if (config != null) Save(config);
        }

        public static void Flush() => AutoSaver.Flush();

        public static void Save(AppConfig config)
        {
            AutoSaver.CancelPending();
            try
            {
                SaveToPath(config, AppDataPaths.GetFilePath(ConfigFileName));
            }
            catch (Exception ex)
            {
                AppLogger.Error("Failed to save the configuration.", ex);
            }
        }

        internal static void SaveToPath(AppConfig config, string configPath)
        {
            string json = JsonSerializer.Serialize(config, SerializerOptions);
            lock (SaveSync)
            {
                string? directory = Path.GetDirectoryName(configPath);
                if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
                string temporaryPath = configPath + ".tmp";
                File.WriteAllText(temporaryPath, json);
                File.Move(temporaryPath, configPath, overwrite: true);
            }
        }
    }
}
