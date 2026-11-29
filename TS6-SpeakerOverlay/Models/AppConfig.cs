using CommunityToolkit.Mvvm.ComponentModel;
using System.Text.Json.Serialization;
using System.Windows.Media;
using MediaColor = System.Windows.Media.Color;

namespace TS6_SpeakerOverlay.Models
{
    // 显示模式使用显式数值，避免新增选项改变旧配置的含义。
    public enum AvatarMode
    {
        Avatar = 0,     // 显示头像 (默认)
        Indicator = 1,  // 仅指示灯 (纯色圆点)
        None = 2,       // 纯文字 (隐藏左侧圆圈)
        AvatarOnly = 3  // 仅显示头像，状态以头像角标呈现
    }

    public enum OverlayPosition
    {
        TopLeft, TopCenter, TopRight, CenterLeft, CenterRight, BottomLeft, BottomCenter, BottomRight
    }

    public partial class AppConfig : ObservableObject
    {
        public const string DefaultNameFontFamily = "Microsoft YaHei UI, Segoe UI Variable Text, Segoe UI";
        [ObservableProperty] private double _windowTop = 50;
        [ObservableProperty] private double _windowLeft = 50;
        [ObservableProperty] private System.Windows.VerticalAlignment _userListAlignment = System.Windows.VerticalAlignment.Top;
        [ObservableProperty] private System.Windows.HorizontalAlignment _userListHorizontalAlignment = System.Windows.HorizontalAlignment.Left;
        [ObservableProperty] private OverlayPosition? _positionPreset;
        [ObservableProperty] private bool _snapToScreenEdges = true;
        [ObservableProperty] private double _screenEdgeGap = 16;

        partial void OnUserListAlignmentChanged(System.Windows.VerticalAlignment value)
        {
            if (value is not (System.Windows.VerticalAlignment.Top or System.Windows.VerticalAlignment.Center or System.Windows.VerticalAlignment.Bottom))
                UserListAlignment = System.Windows.VerticalAlignment.Top;
        }

        partial void OnUserListHorizontalAlignmentChanged(System.Windows.HorizontalAlignment value)
        {
            if (value is not (System.Windows.HorizontalAlignment.Left or System.Windows.HorizontalAlignment.Center or System.Windows.HorizontalAlignment.Right))
                UserListHorizontalAlignment = System.Windows.HorizontalAlignment.Left;
        }

        partial void OnPositionPresetChanged(OverlayPosition? value)
        {
            if (value.HasValue && !Enum.IsDefined(value.Value)) PositionPreset = null;
        }

        partial void OnScreenEdgeGapChanged(double value)
        {
            double normalized = double.IsFinite(value) ? Math.Clamp(value, 0, 80) : 16;
            if (normalized != value) ScreenEdgeGap = normalized;
        }

        [ObservableProperty] private double _uiScale = 1.0; 
        [ObservableProperty] private double _backgroundOpacity = 0.6;
        [ObservableProperty] private double _fontSize = 14.0;
        [ObservableProperty] private string _nameFontFamily = DefaultNameFontFamily;

        partial void OnNameFontFamilyChanged(string value)
        {
            string normalized = string.IsNullOrWhiteSpace(value) ? DefaultNameFontFamily : value.Trim();
            if (normalized != value) NameFontFamily = normalized;
        }

        partial void OnFontSizeChanged(double value)
        {
            double normalized = double.IsFinite(value) ? Math.Clamp(value, 10, 36) : 14;
            if (normalized != value) FontSize = normalized;
        }
        [ObservableProperty] private double _itemSpacing = 4.0;
        [ObservableProperty] private double _avatarSize = 20.0;
        
        // [修改] 将 bool 改为枚举，支持三种模式
        [ObservableProperty] private AvatarMode _avatarDisplayMode = AvatarMode.Avatar;

        [ObservableProperty] private bool _enableNotifications = true;
        [ObservableProperty] private bool _enableServerNotifications = true;
        [ObservableProperty] private bool _enableChannelNotifications = true;
        [ObservableProperty] private bool _showOnlyTalking = false;
        [ObservableProperty] private bool _prioritizeSpeakers = false;
        [ObservableProperty] private bool _horizontalAvatarOnly = false;
        [ObservableProperty] private int _maxVisibleUsers = 0;

        partial void OnMaxVisibleUsersChanged(int value)
        {
            int normalized = Math.Clamp(value, 0, 30);
            if (normalized != value) MaxVisibleUsers = normalized;
        }

        [ObservableProperty] private bool _enableGlobalHotkeys = false;
        [ObservableProperty] private bool _isLocked = false;
        [ObservableProperty] private bool _autoStart = false;
        [ObservableProperty] private bool _autoOpenWithTeamSpeak = false;
        [ObservableProperty] private bool _checkUpdatesOnStartup = true;
        [ObservableProperty]
        [NotifyPropertyChangedFor(nameof(TalkingBrush))]
        [NotifyPropertyChangedFor(nameof(TalkingSurfaceBrush))]
        [NotifyPropertyChangedFor(nameof(TalkingGlowEffect))]
        private string _talkingColor = "#19B889";
        [ObservableProperty] private string _language = "zh-CN";
        [ObservableProperty] private string _selectedServerUniqueIdentifier = string.Empty;
        [ObservableProperty] private int _remoteAppPort = 5899;
        [ObservableProperty] private bool _autoDetectRemoteAppPort = true;

        private string? _cachedTalkingColorKey;
        private SolidColorBrush? _talkingBrush;
        private SolidColorBrush? _talkingSurfaceBrush;
        private System.Windows.Media.Effects.DropShadowEffect? _talkingGlowEffect;

        [JsonIgnore]
        public SolidColorBrush TalkingBrush
        {
            get
            {
                EnsureTalkingResources();
                return _talkingBrush!;
            }
        }

        [JsonIgnore]
        public SolidColorBrush TalkingSurfaceBrush
        {
            get
            {
                EnsureTalkingResources();
                return _talkingSurfaceBrush!;
            }
        }

        [JsonIgnore]
        public System.Windows.Media.Effects.DropShadowEffect TalkingGlowEffect
        {
            get
            {
                EnsureTalkingResources();
                return _talkingGlowEffect!;
            }
        }

        private void EnsureTalkingResources()
        {
            if (_talkingBrush != null && string.Equals(_cachedTalkingColorKey, TalkingColor, StringComparison.Ordinal))
                return;

            MediaColor color = GetTalkingColor();
            var brush = new SolidColorBrush(color);
            brush.Freeze();
            var surface = new SolidColorBrush(MediaColor.FromArgb(0x32, color.R, color.G, color.B));
            surface.Freeze();
            var glow = new System.Windows.Media.Effects.DropShadowEffect
            {
                Color = color, BlurRadius = 7, ShadowDepth = 0, Opacity = 0.72
            };
            glow.Freeze();

            _talkingBrush = brush;
            _talkingSurfaceBrush = surface;
            _talkingGlowEffect = glow;
            _cachedTalkingColorKey = TalkingColor;
        }

        private MediaColor GetTalkingColor()
        {
            try
            {
                return (MediaColor)System.Windows.Media.ColorConverter.ConvertFromString(TalkingColor);
            }
            catch
            {
                return MediaColor.FromRgb(0x19, 0xB8, 0x89);
            }
        }

        public void ResetDefaults()
        {
            UiScale = 1.0;
            UserListAlignment = System.Windows.VerticalAlignment.Top;
            UserListHorizontalAlignment = System.Windows.HorizontalAlignment.Left;
            PositionPreset = null;
            SnapToScreenEdges = true;
            ScreenEdgeGap = 16;
            BackgroundOpacity = 0.6;
            FontSize = 14.0;
            NameFontFamily = DefaultNameFontFamily;
            ItemSpacing = 4.0;
            AvatarSize = 20.0;
            AvatarDisplayMode = AvatarMode.Avatar; // 默认显示头像
            EnableNotifications = true;
            EnableServerNotifications = true;
            EnableChannelNotifications = true;
            ShowOnlyTalking = false;
            PrioritizeSpeakers = false;
            HorizontalAvatarOnly = false;
            MaxVisibleUsers = 0;
            EnableGlobalHotkeys = false;
            IsLocked = false;
            AutoStart = false;
            AutoOpenWithTeamSpeak = false;
            CheckUpdatesOnStartup = true;
            TalkingColor = "#19B889";
            SelectedServerUniqueIdentifier = string.Empty;
            RemoteAppPort = 5899;
            AutoDetectRemoteAppPort = true;
        }
    }
}
