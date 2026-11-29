using System;
using System.Windows;
using System.Windows.Input;
using System.Windows.Threading;
using TS6_SpeakerOverlay.Helpers;
using TS6_SpeakerOverlay.Models;
using TS6_SpeakerOverlay.ViewModels;
using KeyEventArgs = System.Windows.Input.KeyEventArgs;
using MouseEventArgs = System.Windows.Input.MouseEventArgs;

namespace TS6_SpeakerOverlay
{
    public partial class MainWindow : Window
    {
        private readonly DispatcherTimer? _topmostTimer;
        private readonly DispatcherTimer _dragInputTimer;
        private readonly OverlayPlacementController _placement;
        private readonly MainViewModel _viewModel;
        private readonly bool _enableShellIntegration;
        private readonly GlobalHotkeyService? _hotkeys;
        private TrayIconHelper? _trayIcon;
        private Views.SettingsWindow? _settingsWindow;
        private bool _isDragging;

        public MainWindow() : this(new MainViewModel(), true) { }

        internal MainWindow(MainViewModel viewModel, bool enableShellIntegration = false)
        {
            InitializeComponent();
            DataContext = _viewModel = viewModel;
            _enableShellIntegration = enableShellIntegration;
            _placement = new OverlayPlacementController(this, viewModel.Config);
            // Sample while captured even if the pointer is stationary or another
            // app owns keyboard focus. A Shift release must rebase immediately.
            _dragInputTimer = new DispatcherTimer(DispatcherPriority.Input) { Interval = TimeSpan.FromMilliseconds(16) };
            _dragInputTimer.Tick += (_, _) => UpdateDrag();
            viewModel.PositionPresetRequested += _placement.ApplyPreset;
            viewModel.PropertyChanged += ViewModel_PropertyChanged;
            viewModel.Config.PropertyChanged += Config_PropertyChanged;
            if (enableShellIntegration)
            {
                _trayIcon = new TrayIconHelper(this, GetIsLocked, Lock, Unlock, OpenSettings, RefreshData,
                    trayIcon => _trayIcon = trayIcon);
                _hotkeys = new GlobalHotkeyService(this, ToggleLock, ToggleVisibility);
            }

            Loaded += MainWindow_Loaded;
            Closing += MainWindow_Closing;
            KeyDown += MainWindow_KeyDown;
            MouseDown += MainWindow_MouseDown;
            MouseMove += MainWindow_MouseMove;
            MouseUp += MainWindow_MouseUp;
            LostMouseCapture += (_, _) => EndDrag();
            if (enableShellIntegration)
            {
                _topmostTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
                _topmostTimer.Tick += (_, _) => WindowHelper.ForceTopMost(this);
                _topmostTimer.Start();
            }
        }

        private void MainWindow_Loaded(object sender, RoutedEventArgs e)
        {
            Left = _viewModel.Config.WindowLeft;
            Top = _viewModel.Config.WindowTop;
            WindowHelper.HideFromTaskSwitcher(this);
            _placement.EnsureVisible();
            if (_viewModel.Config.PositionPreset is OverlayPosition preset) _placement.ApplyPreset(preset);
            if (_viewModel.IsOverlayLocked) WindowHelper.EnableClickThrough(this);
            ApplyGlobalHotkeys();
            _trayIcon?.UpdateTrayIcon();
        }

        private void Config_PropertyChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs e)
        {
            if (e.PropertyName == nameof(AppConfig.EnableGlobalHotkeys))
                ApplyGlobalHotkeys();
        }

        private void ApplyGlobalHotkeys()
        {
            if (_hotkeys == null) return;
            bool enabled = _viewModel.Config.EnableGlobalHotkeys;
            bool ok = _hotkeys.SetEnabled(enabled);
            _viewModel.GlobalHotkeysUnavailable = enabled && !ok;
        }

        private void ToggleVisibility()
        {
            if (Visibility == Visibility.Visible)
            {
                Hide();
                _trayIcon?.UpdateTrayIcon();
            }
            else
            {
                ShowOverlay();
            }
        }

        private void MainWindow_Closing(object? sender, System.ComponentModel.CancelEventArgs e)
        {
            if (_enableShellIntegration)
            {
                SaveWindowPosition();
                _viewModel.SaveConfig();
            }
            if (_trayIcon == null) return;
            e.Cancel = true;
            Hide();
            _trayIcon.UpdateTrayIcon();
        }

        private void MainWindow_MouseDown(object sender, MouseButtonEventArgs e)
        {
            if (e.ChangedButton != MouseButton.Left || GetIsLocked()) return;
            _isDragging = _placement.BeginDrag();
            if (!_isDragging) return;
            if (!CaptureMouse()) EndDrag();
            else _dragInputTimer.Start();
        }

        private void MainWindow_MouseMove(object sender, MouseEventArgs e)
            => UpdateDrag();

        private void UpdateDrag()
        {
            if (!_isDragging) return;
            if (GetIsLocked())
            {
                EndDrag();
                ReleaseMouseCapture();
                return;
            }
            _placement.Drag();
        }

        private void MainWindow_MouseUp(object sender, MouseButtonEventArgs e)
        {
            if (!_isDragging || e.ChangedButton != MouseButton.Left) return;
            EndDrag();
            ReleaseMouseCapture();
        }

        private void EndDrag()
        {
            _isDragging = false;
            _dragInputTimer.Stop();
            _placement.EndDrag();
        }

        private void SaveWindowPosition()
        {
            _viewModel.Config.WindowLeft = Left;
            _viewModel.Config.WindowTop = Top;
        }

        private void RefreshData() => _viewModel.RefreshData();

        private void OpenSettings()
        {
            if (_settingsWindow is { } existing)
            {
                if (existing.WindowState == WindowState.Minimized)
                    existing.WindowState = WindowState.Normal;
                existing.Activate();
                return;
            }

            var window = new Views.SettingsWindow(_viewModel);
            _settingsWindow = window;
            window.Closed += (_, _) => _settingsWindow = null;
            window.Show();
        }

        public void ShowOverlay()
        {
            Show();
            Activate();
            _trayIcon?.UpdateTrayIcon();
        }

        private void MainWindow_KeyDown(object sender, KeyEventArgs e)
        {
            if (e.Key != Key.L || Keyboard.Modifiers != ModifierKeys.Control) return;
            ToggleLock();
            e.Handled = true;
        }

        private void ViewModel_PropertyChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs e)
        {
            if (e.PropertyName != nameof(MainViewModel.IsOverlayLocked)) return;
            ApplyLockState(_viewModel.IsOverlayLocked);
        }

        private void ApplyLockState(bool isLocked)
        {
            if (isLocked)
            {
                if (_isDragging)
                {
                    EndDrag();
                    ReleaseMouseCapture();
                }
                WindowHelper.EnableClickThrough(this);
            }
            else
            {
                WindowHelper.DisableClickThrough(this);
            }
            _trayIcon?.UpdateTrayIcon();
        }

        private bool GetIsLocked() => _viewModel.IsOverlayLocked;

        private void Lock()
        {
            if (_viewModel.IsOverlayLocked) return;
            _viewModel.IsOverlayLocked = true;
        }

        private void Unlock()
        {
            if (!_viewModel.IsOverlayLocked) return;
            _viewModel.IsOverlayLocked = false;
        }

        private void ToggleLock()
        {
            if (GetIsLocked()) Unlock(); else Lock();
        }

        protected override void OnClosed(EventArgs e)
        {
            _topmostTimer?.Stop();
            _dragInputTimer.Stop();
            _viewModel.PositionPresetRequested -= _placement.ApplyPreset;
            _viewModel.PropertyChanged -= ViewModel_PropertyChanged;
            _viewModel.Config.PropertyChanged -= Config_PropertyChanged;
            _hotkeys?.Dispose();
            _placement.Dispose();
            _trayIcon?.Dispose();
            _viewModel.Dispose();
            base.OnClosed(e);
        }
    }
}
