using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using TS6_SpeakerOverlay.Helpers;
using TS6_SpeakerOverlay.Models;
using TS6_SpeakerOverlay.Services;
using TS6_SpeakerOverlay.ViewModels;
using TS6_SpeakerOverlay.Views;
using Size = System.Windows.Size;
using RadioButton = System.Windows.Controls.RadioButton;
using ComboBox = System.Windows.Controls.ComboBox;
using CheckBox = System.Windows.Controls.CheckBox;
using Button = System.Windows.Controls.Button;

internal static class SettingsOrganizationChecks
{
    internal static readonly string[] Categories = ["Display", "Connection", "Notifications", "Application", "About"];
    private static readonly string[][] ExpectedBindings =
    [
        ["Config.AvatarDisplayMode", "Config.ShowOnlyTalking", "Config.FontSize", "Config.NameFontFamily", "Config.AvatarSize", "Config.BackgroundOpacity",
            "Config.UserListAlignment", "Config.ScreenEdgeGap", "Config.SnapToScreenEdges", "Config.ItemSpacing", "Config.UiScale"],
        ["SelectedServer", "Config.RemoteAppPort", "Config.AutoDetectRemoteAppPort"],
        ["Config.EnableNotifications", "Config.EnableServerNotifications", "Config.EnableChannelNotifications"],
        ["Config.AutoStart", "Config.AutoOpenWithTeamSpeak", "Config.EnableGlobalHotkeys"],
        ["Config.CheckUpdatesOnStartup"]
    ];
    private static int _checks;
    private static void Check(bool value, string name)
    {
        if (!value) throw new InvalidOperationException("FAIL: " + name);
        _checks++;
        Console.WriteLine("PASS: " + name);
    }

    private static IEnumerable<DependencyObject> Descendants(DependencyObject parent)
    {
        foreach (object child in LogicalTreeHelper.GetChildren(parent))
            if (child is DependencyObject node)
            {
                yield return node;
                foreach (var descendant in Descendants(node)) yield return descendant;
            }
    }

    private static IEnumerable<DependencyObject> VisualDescendants(DependencyObject parent)
    {
        for (int index = 0; index < VisualTreeHelper.GetChildrenCount(parent); index++)
        {
            var child = VisualTreeHelper.GetChild(parent, index);
            yield return child;
            foreach (var descendant in VisualDescendants(child)) yield return descendant;
        }
    }

    private static bool BoundTo(DependencyObject node, DependencyProperty property, string path) =>
        BindingOperations.GetBinding(node, property)?.Path.Path == path;

    private static readonly DependencyProperty[] BoundProperties =
        [ToggleButton.IsCheckedProperty, Selector.SelectedValueProperty, Selector.SelectedItemProperty, RangeBase.ValueProperty, System.Windows.Controls.TextBox.TextProperty];

    private static T BoundControl<T>(SettingsWindow window, string category, string path) where T : DependencyObject =>
        Descendants((DependencyObject)window.FindName(category + "Settings")).OfType<T>()
            .Single(node => BoundProperties.Any(property => BoundTo(node, property, path)));

    private static void Arrange(SettingsWindow window, double width = 960, double height = 720)
    {
        var root = (FrameworkElement)window.Content;
        root.Measure(new Size(width, height));
        root.Arrange(new Rect(0, 0, width, height));
        root.UpdateLayout();
    }

    internal static void Select(SettingsWindow window, string category)
    {
        ((RadioButton)window.FindName("Nav" + category)).IsChecked = true;
        Arrange(window);
    }

    internal static int Run()
    {
        foreach (var language in LanguageHelper.SupportedLanguages)
        {
            using var service = new Ts6Service(65534, false);
            using var vm = new MainViewModel(new AppConfig { Language = language.Code }, service, false);
            var window = new SettingsWindow(vm);
            Arrange(window);
            Check(((RadioButton)window.FindName("NavDisplay")).IsChecked == true, language.Code + " opens appearance by default");
            Check(!window.AllowsTransparency && window.Background is SolidColorBrush { Color.A: 255 }
                && TextOptions.GetTextRenderingMode(window) == TextRenderingMode.ClearType,
                language.Code + " settings use ClearType on an opaque window");
            Check(window.FontSize == 14 && ((RadioButton)window.FindName("NavDisplay")).FontSize == 14
                && ((ComboBox)window.FindName("LanguageSelector")).FontSize == 14,
                language.Code + " settings use 14-unit body text and controls");
            var root = (FrameworkElement)window.Content;
            Check(window.FindName("NavAbout") is RadioButton, language.Code + " About is a separate sidebar entry");
            var buttons = Categories.Select(category => (RadioButton)window.FindName("Nav" + category)).ToArray();
            var positions = buttons.Select(button => button.TranslatePoint(new System.Windows.Point(), root)).ToArray();
            Check(window.FindName("NavPosition") == null
                && positions.Select(point => point.X).Distinct().Count() == 1
                && positions.Zip(positions.Skip(1)).All(pair => pair.First.Y < pair.Second.Y)
                && positions[0].X < 32, language.Code + " has five categories in a left sidebar");
            Check(buttons.All(button => button.Tag is Geometry)
                && buttons.Select(button => button.Tag.ToString()).Distinct().Count() == buttons.Length,
                language.Code + " each category has a distinct icon");
            Arrange(window, window.MinWidth, window.MinHeight);
            var quickPositions = Descendants((DependencyObject)window.FindName("DisplaySettings"))
                .OfType<Button>().Where(button => button.Tag is OverlayPosition).ToArray();
            Check(quickPositions.Length == 8 && quickPositions.All(button =>
            {
                double slotWidth = System.Windows.Controls.Primitives.LayoutInformation.GetLayoutSlot(button).Width;
                return slotWidth + 0.5 >= button.ActualWidth + button.Margin.Left + button.Margin.Right;
            }), language.Code + " all eight quick position buttons fit at the minimum window width");
            Arrange(window);
            var advanced = (Expander)window.FindName("AdvancedOverlaySettings");
            Check(window.FindName("ConnectionDetails") == null, language.Code + " connection settings have no collapsible diagnostics wrapper");
            Check(!advanced.IsExpanded, language.Code + " advanced settings start collapsed");
            var languageSelector = (ComboBox)window.FindName("LanguageSelector");
            var comboToggle = (ToggleButton)languageSelector.Template.FindName("ToggleButton", languageSelector);
            var flag = VisualDescendants(comboToggle).OfType<System.Windows.Controls.Image>().Single();
            var nativeName = VisualDescendants(comboToggle).OfType<TextBlock>().Single();
            string country = language.Code switch
            {
                "zh-CN" => "China",
                "en-US" => "UnitedStates",
                "ko-KR" => "SouthKorea",
                "de-DE" => "Germany",
                "es-ES" => "Spain",
                "fr-FR" => "France",
                "ru-RU" => "Russia",
                _ => throw new InvalidOperationException("Missing expected flag")
            };
            Check(flag.Source is DrawingImage && Equals(flag.Source, window.FindResource("LanguageFlag" + country))
                && nativeName.Text == language.NativeName && languageSelector.SelectionBoxItemTemplate == comboToggle.ContentTemplate
                && comboToggle.ContentTemplate == languageSelector.ItemTemplate
                && System.Windows.Controls.TextSearch.GetTextPath(languageSelector) == nameof(LanguageHelper.LanguageOption.NativeName),
                language.Code + " shows its flag and native name in the language list and selected value");
            string configBefore = JsonSerializer.Serialize(vm.Config);
            foreach (string category in Categories)
            {
                Select(window, category);
                var scrollers = Categories.Select(name => (ScrollViewer)window.FindName(name == "Display" ? "SettingsScroller" : name + "Scroller")).ToArray();
                Check(scrollers.Count(scroller => scroller.Visibility == Visibility.Visible) == 1
                    && scrollers[Array.IndexOf(Categories, category)].Visibility == Visibility.Visible,
                    language.Code + " shows only " + category + " controls");
                var nav = (RadioButton)window.FindName("Nav" + category);
                var label = new TextBlock { Text = (string)nav.Content, FontFamily = nav.FontFamily, FontSize = nav.FontSize, FontWeight = nav.FontWeight };
                label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                Check(label.DesiredSize.Width <= nav.ActualWidth - 54, language.Code + " " + category + " navigation label fits");
                foreach (string path in ExpectedBindings[Array.IndexOf(Categories, category)])
                {
                    var controls = Descendants((DependencyObject)window.FindName(category + "Settings"));
                    Check(controls.Count(node => BoundProperties.Any(property => BoundTo(node, property, path))) == (path == "Config.FontSize" ? 2 : 1),
                        language.Code + " " + path + " has its expected controls in the correct category");
                }
                var selector = (ComboBox)window.FindName("LanguageSelector");
                Check(selector.Visibility == Visibility.Visible && selector.ActualHeight > 0
                    && selector.TranslatePoint(new System.Windows.Point(), root).X < 32,
                    language.Code + " language stays available in the sidebar on " + category);
                Check(((FrameworkElement)window.FindName("PreviewRail")).Visibility ==
                    (category == "Display" ? Visibility.Visible : Visibility.Collapsed),
                    language.Code + " preview appears only on the overlay page");
            }
            Check(JsonSerializer.Serialize(vm.Config) == configBefore, language.Code + " category navigation preserves all preferences");
            var appButtons = Descendants((DependencyObject)window.FindName("ApplicationSettings")).OfType<Button>().ToArray();
            var aboutButtons = Descendants((DependencyObject)window.FindName("AboutSettings")).OfType<Button>().ToArray();
            Check(!appButtons.Any(button => ReferenceEquals(button.Command, vm.CheckForUpdatesCommand) || ReferenceEquals(button.Command, vm.OpenUpdateCommand))
                && aboutButtons.Count(button => ReferenceEquals(button.Command, vm.CheckForUpdatesCommand)) == 1
                && aboutButtons.Count(button => ReferenceEquals(button.Command, vm.OpenUpdateCommand)) == 1,
                language.Code + " update actions are exclusive to About");
            Select(window, "Connection");
            Check(((FrameworkElement)window.FindName("AutoDetectPortToggle")).ActualHeight > 0
                && ((FrameworkElement)window.FindName("DetectRemoteAppButton")).ActualHeight > 0
                && ((FrameworkElement)window.FindName("PortDetectionStatus")).ActualHeight > 0,
                language.Code + " connection controls are laid out without expanding a section");
            var selectorPanel = (FrameworkElement)window.FindName("ServerSelectorPanel");
            Check(selectorPanel.Visibility == Visibility.Collapsed, language.Code + " hides server selection without multiple servers");
            vm.Servers.Add(new Ts6Server { Name = "First server" });
            Check(selectorPanel.Visibility == Visibility.Collapsed, language.Code + " hides server selection for one server");
            vm.Servers.Add(new Ts6Server { Name = "Second server" });
            Check(selectorPanel.Visibility == Visibility.Visible, language.Code + " shows server selection for multiple servers");
            ((Button)window.FindName("ConnectionRefreshButton")).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Check(vm.ConnectionStatus == LanguageHelper.GetString("Lang_Status_RemoteUnavailable"), language.Code + " connection refresh action remains wired");
            Select(window, "Notifications");
            vm.Config.EnableNotifications = false;
            Arrange(window);
            Check(!BoundControl<CheckBox>(window, "Notifications", "Config.EnableServerNotifications").IsEnabled
                && !BoundControl<CheckBox>(window, "Notifications", "Config.EnableChannelNotifications").IsEnabled,
                language.Code + " notification master switch disables both child options");
            Check(((FrameworkElement)window.FindName("NotificationOptions")).Visibility == Visibility.Collapsed,
                language.Code + " disabled notifications hide their child options");
            Select(window, "Display");
            var swatch = Descendants((DependencyObject)window.FindName("DisplaySettings")).OfType<Button>().Single(button => Equals(button.Tag, "#58BEFF"));
            swatch.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Check(vm.Config.TalkingColor == "#58BEFF", language.Code + " talking color presets remain interactive");
            BoundControl<ComboBox>(window, "Display", "Config.AvatarDisplayMode").SelectedValue = AvatarMode.AvatarOnly;
            BoundControl<Slider>(window, "Display", "Config.FontSize").Value = 20;
            Select(window, "Application");
            Select(window, "Display");
            Check(vm.Config.AvatarDisplayMode == AvatarMode.AvatarOnly && vm.Config.FontSize == 20,
                language.Code + " category switches retain live appearance changes");
            advanced.ApplyTemplate();
            var advancedToggle = (ToggleButton)advanced.Template.FindName("SectionToggle", advanced);
            advancedToggle.IsChecked = true;
            Arrange(window);
            Check(advanced.IsExpanded
                && ((ContentPresenter)advanced.Template.FindName("ExpandedContent", advanced)).ActualHeight > 0,
                language.Code + " expanding advanced settings lays out secondary controls");
            var appearanceScroller = (ScrollViewer)window.FindName("SettingsScroller");
            // Force overflow to test scroll retention even when the refined
            // layout fits the regular viewport without scrolling.
            appearanceScroller.Height = 240;
            Arrange(window);
            appearanceScroller.ScrollToBottom();
            Arrange(window);
            double savedOffset = appearanceScroller.VerticalOffset;
            Select(window, "Application");
            ((ScrollViewer)window.FindName("ApplicationScroller")).ScrollToBottom();
            Arrange(window);
            Select(window, "Display");
            Check(savedOffset > 0 && appearanceScroller.VerticalOffset == savedOffset,
                language.Code + " categories retain independent scroll positions");
            appearanceScroller.ClearValue(FrameworkElement.HeightProperty);
            Select(window, "Application");
            LanguageHelper.SetLanguage(language.Code == "en-US" ? "de-DE" : "en-US");
            Arrange(window);
            Check(((RadioButton)window.FindName("NavApplication")).IsChecked == true,
                language.Code + " language switching preserves selected category");
            window.Close();
        }
        LanguageHelper.SetLanguage("en-US");
        return _checks;
    }

    internal static void RenderPreviews(string directory)
    {
        Directory.CreateDirectory(directory);
        foreach (var language in LanguageHelper.SupportedLanguages)
        {
            using var service = new Ts6Service(65534, false);
            using var vm = new MainViewModel(new AppConfig { Language = language.Code }, service, false);
            var window = new SettingsWindow(vm);
            foreach (string category in Categories)
            {
                Select(window, category);
                Save(window, Path.Combine(directory, language.Code + "-" + category + ".png"));
                if (language.Code == "zh-CN" && category == "Display")
                    Save(window, Path.Combine(directory, "zh-CN-Display-125.png"), 120);
                if (category == "Display" || category == "Application")
                {
                    ((Expander)window.FindName(category == "Display" ? "AdvancedOverlaySettings" : "ApplicationDetails")).IsExpanded = true;
                    Arrange(window);
                    ((ScrollViewer)window.FindName(category == "Display" ? "SettingsScroller" : "ApplicationScroller")).ScrollToBottom();
                    Arrange(window);
                    Save(window, Path.Combine(directory, language.Code + "-" + category + "-bottom.png"));
                }
            }
            window.Close();
        }
    }

    private static void Save(SettingsWindow window, string path, int dpi = 96)
    {
        var bitmap = new RenderTargetBitmap(960 * dpi / 96, 720 * dpi / 96, dpi, dpi, PixelFormats.Pbgra32);
        bitmap.Render((FrameworkElement)window.Content);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using var stream = File.Create(path);
        encoder.Save(stream);
    }
}
