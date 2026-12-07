[CmdletBinding()]
param(
    [string]$RootDir = $PSScriptRoot,
    [switch]$ValidateOnly
)

$ErrorActionPreference = "Stop"
if (-not $RootDir) { $RootDir = $PSScriptRoot }
if (-not $RootDir) { $RootDir = Split-Path -Parent $MyInvocation.MyCommand.Path }

Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$prefsFile = Join-Path $RootDir "launcher_prefs.bat"
$configFile = Join-Path $RootDir "config.bat"
$assetsDir = Join-Path $RootDir "assets"
if (-not (Test-Path -LiteralPath $assetsDir)) {
    New-Item -ItemType Directory -Path $assetsDir -Force | Out-Null
}

# --- Hardware detection ---
$gpuLabel = "AMD Radeon GPU"
$vramGb = 0.0
try {
    $reg = "HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*"
    Get-ItemProperty $reg -ErrorAction SilentlyContinue | Where-Object { $_.DriverDesc } | ForEach-Object {
        $d = [string]$_.DriverDesc
        if ($d -match "AMD|Radeon" -or $gpuLabel -eq "AMD Radeon GPU") {
            $gpuLabel = $d.Trim()
        }
        $m = $_."HardwareInformation.qwMemorySize"
        if ($null -eq $m) { $m = $_."HardwareInformation.MemorySize" }
        if ($m -is [byte[]] -and $m.Length -ge 4) { $m = [BitConverter]::ToUInt32($m, 0) }
        if ($m) {
            $gb = [math]::Round([uint64]$m / 1GB, 1)
            if ($gb -gt $vramGb) { $vramGb = $gb }
        }
    }
} catch {}

$ramGb = 0.0
try {
    $os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
    if ($os) { $ramGb = [math]::Round($os.TotalVisibleMemorySize / 1MB, 1) }
} catch {}

# --- Load config & prefs ---
$gameDir = ""
$gameExe = ""
if (Test-Path -LiteralPath $configFile) {
    foreach ($line in Get-Content -LiteralPath $configFile -Encoding UTF8 -ErrorAction SilentlyContinue) {
        if ($line -match '^\s*set\s+"GAME_DIR=([^"]*)"') { $gameDir = $Matches[1] }
        if ($line -match '^\s*set\s+"GAME_EXE=([^"]*)"') { $gameExe = $Matches[1] }
    }
    if ($gameDir -and $gameExe) {
        $gameExe = $gameExe.Replace("%GAME_DIR%", $gameDir)
    }
}

$profile = "series_x"
$fsrMl = "1"
$sharpness = "0.50"
$fgMode = "1"
$vsyncMode = "0"

if (Test-Path -LiteralPath $prefsFile) {
    foreach ($line in Get-Content -LiteralPath $prefsFile -Encoding UTF8 -ErrorAction SilentlyContinue) {
        if ($line -match 'set\s+"KAIXABANK_PROFILE=([^"]+)"') { $profile = $Matches[1].Trim() }
        if ($line -match 'set\s+"KAIXABANK_FSR_ML=([01])"') { $fsrMl = $Matches[1] }
        if ($line -match 'set\s+"KAIXABANK_SHARPNESS=([^"]+)"') { $sharpness = $Matches[1].Trim() }
        if ($line -match 'set\s+"KAIXABANK_FG=([01])"') { $fgMode = $Matches[1] }
        if ($line -match 'set\s+"KAIXABANK_VSYNC=([01])"') { $vsyncMode = $Matches[1] }
    }
}
if ($profile -notin @("series_x", "series_s")) { $profile = "series_x" }

# --- XAML (GTA 6 / Vice City Neon Sunset Palette) ---
[xml]$xaml = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="kaixabank Launcher"
        Width="960" Height="600"
        WindowStartupLocation="CenterScreen"
        WindowStyle="None"
        AllowsTransparency="True"
        Background="Transparent"
        ResizeMode="NoResize">
    <Window.Resources>
        <Style x:Key="ViceRadio" TargetType="RadioButton">
            <Setter Property="Foreground" Value="#F8EEFF"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="RadioButton">
                        <Border x:Name="CardBorder" CornerRadius="14" Padding="16,14" BorderThickness="1.6"
                                BorderBrush="#44FF6FB5" Background="#88190B2E">
                            <Border.RenderTransform>
                                <ScaleTransform ScaleX="1" ScaleY="1" CenterX="180" CenterY="42"/>
                            </Border.RenderTransform>
                            <ContentPresenter/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="CardBorder" Property="BorderBrush" Value="#AAFF9E5E"/>
                                <Setter TargetName="CardBorder" Property="Background" Value="#AA271045"/>
                            </Trigger>
                            <Trigger Property="IsChecked" Value="True">
                                <Setter TargetName="CardBorder" Property="BorderBrush" Value="#FFFF4FA3"/>
                                <Setter TargetName="CardBorder" Property="Background" Value="#CC32114F"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="GlassBtn" TargetType="Button">
            <Setter Property="Foreground" Value="#F4E9FF"/>
            <Setter Property="Background" Value="#6624113F"/>
            <Setter Property="BorderBrush" Value="#55FF6FB5"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Padding" Value="14,8"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bg" CornerRadius="10" Background="{TemplateBinding Background}"
                                BorderBrush="{TemplateBinding BorderBrush}" BorderThickness="{TemplateBinding BorderThickness}"
                                Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bg" Property="Background" Value="#993E1769"/>
                                <Setter TargetName="Bg" Property="BorderBrush" Value="#FFFF8A3D"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="Bg" Property="Background" Value="#CCFF4FA3"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="PlayBtn" TargetType="Button">
            <Setter Property="Foreground" Value="#FFFFFF"/>
            <Setter Property="FontSize" Value="16"/>
            <Setter Property="FontWeight" Value="Bold"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="PlayBg" CornerRadius="14" Padding="24,14">
                            <Border.Background>
                                <LinearGradientBrush StartPoint="0,0" EndPoint="1,1">
                                    <GradientStop Color="#FFFF3D9A" Offset="0"/>
                                    <GradientStop Color="#FFFF7E36" Offset="0.55"/>
                                    <GradientStop Color="#FFFFB84D" Offset="1"/>
                                </LinearGradientBrush>
                            </Border.Background>
                            <Border.Effect>
                                <DropShadowEffect Color="#FF3D9A" BlurRadius="22" ShadowDepth="0" Opacity="0.65"/>
                            </Border.Effect>
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="PlayBg" Property="Opacity" Value="0.93"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="PlayBg" Property="Opacity" Value="0.80"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
    </Window.Resources>

    <Border CornerRadius="20" BorderThickness="1.5" BorderBrush="#88FF5EB3" ClipToBounds="True">
        <Border.Background>
            <LinearGradientBrush StartPoint="0,0" EndPoint="1,1">
                <GradientStop x:Name="GradTop" Color="#0C0519" Offset="0"/>
                <GradientStop x:Name="GradMid" Color="#280B42" Offset="0.45"/>
                <GradientStop x:Name="GradWarm" Color="#7D1B58" Offset="0.78"/>
                <GradientStop x:Name="GradSun" Color="#F06B42" Offset="1"/>
            </LinearGradientBrush>
        </Border.Background>
        <Grid>
            <!-- Optional user slideshow from assets/ -->
            <Image x:Name="BgSlideImage" Stretch="UniformToFill" Opacity="0.24" Visibility="Collapsed"/>
            <Border>
                <Border.Background>
                    <LinearGradientBrush StartPoint="0,0" EndPoint="0,1">
                        <GradientStop Color="#DD0B0517" Offset="0"/>
                        <GradientStop Color="#B8160829" Offset="0.55"/>
                        <GradientStop Color="#E8090414" Offset="1"/>
                    </LinearGradientBrush>
                </Border.Background>
            </Border>

            <!-- Stylized Vice City Sunset + Palm + Skyline Canvas -->
            <Canvas IsHitTestVisible="False" Opacity="0.85">
                <Ellipse x:Name="SunDisc" Width="260" Height="260" Canvas.Right="72" Canvas.Top="70" Opacity="0.34">
                    <Ellipse.Fill>
                        <LinearGradientBrush StartPoint="0,0" EndPoint="0,1">
                            <GradientStop Color="#FFFFD166" Offset="0"/>
                            <GradientStop Color="#FFFF5E99" Offset="0.65"/>
                            <GradientStop Color="#AA6A1B70" Offset="1"/>
                        </LinearGradientBrush>
                    </Ellipse.Fill>
                </Ellipse>
                <!-- City skyline silhouette -->
                <Polygon Points="0,600 0,480 42,480 42,445 78,445 78,492 115,492 115,425 155,425 155,470 208,470 208,410 250,410 250,468 310,468 310,430 355,430 355,490 430,490 430,455 480,455 480,495 575,495 575,420 620,420 620,475 685,475 685,395 735,395 735,455 795,455 795,430 855,430 855,485 910,485 910,450 960,450 960,600"
                         Fill="#66070312"/>
                <!-- Neon horizon accent line -->
                <Rectangle Canvas.Left="0" Canvas.Bottom="0" Width="960" Height="3">
                    <Rectangle.Fill>
                        <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
                            <GradientStop Color="#FF00E5FF" Offset="0"/>
                            <GradientStop Color="#FFFF3D9A" Offset="0.5"/>
                            <GradientStop Color="#FFFFB84D" Offset="1"/>
                        </LinearGradientBrush>
                    </Rectangle.Fill>
                </Rectangle>
            </Canvas>

            <!-- Main layout -->
            <Grid Margin="28,22,28,24">
                <Grid.RowDefinitions>
                    <RowDefinition Height="Auto"/>
                    <RowDefinition Height="*"/>
                    <RowDefinition Height="Auto"/>
                </Grid.RowDefinitions>

                <!-- Top Bar -->
                <Grid x:Name="TitleBar" Grid.Row="0" Background="Transparent" Margin="0,0,0,18">
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="Auto"/>
                    </Grid.ColumnDefinitions>
                    <StackPanel Orientation="Vertical">
                        <StackPanel Orientation="Horizontal" VerticalAlignment="Center">
                            <TextBlock Text="kaixabank" FontSize="30" FontWeight="ExtraBold" Foreground="#FFFFFF">
                                <TextBlock.Effect>
                                    <DropShadowEffect Color="#FF3D9A" BlurRadius="16" ShadowDepth="0" Opacity="0.9"/>
                                </TextBlock.Effect>
                            </TextBlock>
                            <Border CornerRadius="8" Padding="9,3" Margin="14,6,0,0" VerticalAlignment="Center"
                                    Background="#44FF3D9A" BorderBrush="#88FF7E36" BorderThickness="1">
                                <TextBlock Text="VICE EDITION" FontSize="10" FontWeight="Bold" Foreground="#FFFFC9DE"/>
                            </Border>
                        </StackPanel>
                        <TextBlock x:Name="TxtHwStatus" Text="Detecting hardware..." FontSize="12" Foreground="#C8B6E2" Margin="0,4,0,0"/>
                    </StackPanel>

                    <StackPanel Grid.Column="1" Orientation="Horizontal" VerticalAlignment="Top">
                        <Button x:Name="BtnMin" Content="-" Style="{StaticResource GlassBtn}" Width="38" Height="34" Padding="0" Margin="0,0,8,0"/>
                        <Button x:Name="BtnClose" Content="X" Style="{StaticResource GlassBtn}" Width="38" Height="34" Padding="0"/>
                    </StackPanel>
                </Grid>

                <!-- Center Content: 2 Columns -->
                <Grid Grid.Row="1">
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="1.15*"/>
                        <ColumnDefinition Width="20"/>
                        <ColumnDefinition Width="0.95*"/>
                    </Grid.ColumnDefinitions>

                    <!-- Left Column: ONLY 2 Profiles + Executable -->
                    <StackPanel Grid.Column="0">
                        <TextBlock Text="PERFORMANCE PROFILE" FontSize="11" FontWeight="Bold" Foreground="#FF9AE6" Margin="2,0,0,10"/>

                        <RadioButton x:Name="RbSeriesX" GroupName="ProfileGroup" Style="{StaticResource ViceRadio}" Margin="0,0,0,12">
                            <StackPanel>
                                <Grid>
                                    <TextBlock Text="Xbox Series X" FontSize="15" FontWeight="Bold" Foreground="#FFFFFF"/>
                                    <Border HorizontalAlignment="Right" CornerRadius="6" Padding="7,2" Background="#4400E5FF">
                                        <TextBlock Text="RECOMMENDED" FontSize="9.5" FontWeight="Bold" Foreground="#7CF3FF"/>
                                    </Border>
                                </Grid>
                                <TextBlock Text="1920x1080 | series-x | 4K UI | FSR 0.67 + FG | RCAS 0.50 | RT ON"
                                           FontSize="11.5" Foreground="#D4C2EC" TextWrapping="Wrap" Margin="0,5,0,0"/>
                            </StackPanel>
                        </RadioButton>

                        <RadioButton x:Name="RbSeriesS" GroupName="ProfileGroup" Style="{StaticResource ViceRadio}" Margin="0,0,0,18">
                            <StackPanel>
                                <Grid>
                                    <TextBlock Text="Xbox Series S" FontSize="15" FontWeight="Bold" Foreground="#FFFFFF"/>
                                    <Border HorizontalAlignment="Right" CornerRadius="6" Padding="7,2" Background="#44FF9E5E">
                                        <TextBlock Text="SECONDARY" FontSize="9.5" FontWeight="Bold" Foreground="#FFD4AE"/>
                                    </Border>
                                </Grid>
                                <TextBlock Text="1920x1080 | series-s | 4K UI | FSR 0.67 + FG | RCAS 0.50 | RT ON"
                                           FontSize="11.5" Foreground="#D4C2EC" TextWrapping="Wrap" Margin="0,5,0,0"/>
                            </StackPanel>
                        </RadioButton>

                        <TextBlock Text="GAME EXECUTABLE" FontSize="11" FontWeight="Bold" Foreground="#FF9AE6" Margin="2,4,0,8"/>
                        <Grid>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width="*"/>
                                <ColumnDefinition Width="10"/>
                                <ColumnDefinition Width="Auto"/>
                            </Grid.ColumnDefinitions>
                            <TextBox x:Name="TxtExePath" Height="36" VerticalContentAlignment="Center" Padding="10,0"
                                     Background="#99140826" Foreground="#FFFFFF" BorderBrush="#66FF5EB3" BorderThickness="1"
                                     FontSize="12"/>
                            <Button x:Name="BtnBrowse" Grid.Column="2" Content="Browse..." Style="{StaticResource GlassBtn}" Height="36"/>
                        </Grid>

                        <TextBlock x:Name="TxtAssetsHint" Text="Tip: place images (.jpg/.png) in assets\ to use as background."
                                   FontSize="11" Foreground="#A996C8" Margin="2,10,0,0"/>
                    </StackPanel>

                    <!-- Right Column: Modern FSR / Frame Generation / Utilities -->
                    <Border Grid.Column="2" CornerRadius="16" Padding="18,16" Background="#8816092A" BorderBrush="#44FF7E36" BorderThickness="1.2">
                        <StackPanel>
                            <TextBlock Text="GRAPHICS &amp; FRAME PACING" FontSize="11" FontWeight="Bold" Foreground="#FFB878" Margin="0,0,0,14"/>

                            <TextBlock Text="Upscaler (AMD FidelityFX)" FontSize="12" Foreground="#E9DCFA" Margin="0,0,0,6"/>
                            <ComboBox x:Name="CmbFsr" Height="34" Margin="0,0,0,12" FontSize="12.5"
                                      Background="#24113F" Foreground="#140826">
                                <ComboBoxItem Content="FSR 4.1.2 ML (Enabled)"/>
                                <ComboBoxItem Content="Title Base Upscaler (Disabled)"/>
                            </ComboBox>

                            <TextBlock Text="FSR Sharpness" FontSize="12" Foreground="#E9DCFA" Margin="0,0,0,6"/>
                            <ComboBox x:Name="CmbSharp" Height="34" Margin="0,0,0,12" FontSize="12.5"
                                      Background="#24113F" Foreground="#140826">
                                <ComboBoxItem Content="0.35 - Balanced"/>
                                <ComboBoxItem Content="0.50 - Sharp (Recommended)"/>
                                <ComboBoxItem Content="0.70 - Extra Sharp"/>
                                <ComboBoxItem Content="0.20 - Soft"/>
                            </ComboBox>

                            <TextBlock Text="Frame Generation" FontSize="12" Foreground="#E9DCFA" Margin="0,0,0,6"/>
                            <ComboBox x:Name="CmbFg" Height="34" Margin="0,0,0,12" FontSize="12.5"
                                      Background="#24113F" Foreground="#140826">
                                <ComboBoxItem Content="FG 2x HUD-less Sync (Smooth pacing)"/>
                                <ComboBoxItem Content="Disabled (Native FPS only)"/>
                            </ComboBox>

                            <TextBlock Text="Synchronization" FontSize="12" Foreground="#E9DCFA" Margin="0,0,0,6"/>
                            <ComboBox x:Name="CmbVsync" Height="34" Margin="0,0,0,16" FontSize="12.5"
                                      Background="#24113F" Foreground="#140826">
                                <ComboBoxItem Content="Low Latency (Allow Tearing)"/>
                                <ComboBoxItem Content="VSync Enabled"/>
                            </ComboBox>

                            <TextBlock Text="QUICK UTILITIES" FontSize="10.5" FontWeight="Bold" Foreground="#00E5FF" Margin="0,2,0,8"/>
                            <UniformGrid Columns="3">
                                <Button x:Name="BtnWarm" Content="Warm Shaders" Style="{StaticResource GlassBtn}" Margin="0,0,6,0" Padding="8,7"/>
                                <Button x:Name="BtnLogs" Content="Open Logs" Style="{StaticResource GlassBtn}" Margin="3,0,3,0" Padding="8,7"/>
                                <Button x:Name="BtnCleanTemp" Content="Clean Temp" Style="{StaticResource GlassBtn}" Margin="6,0,0,0" Padding="8,7"/>
                            </UniformGrid>
                        </StackPanel>
                    </Border>
                </Grid>

                <!-- Footer: Status + Play Button -->
                <Grid Grid.Row="2" Margin="0,18,0,0">
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="Auto"/>
                    </Grid.ColumnDefinitions>
                    <StackPanel VerticalAlignment="Center">
                        <TextBlock x:Name="TxtStatusMsg" Text="Ready | F2 Free Cursor | F9 Perf Panel | F10 Settings"
                                   FontSize="12" Foreground="#DCD0F0"/>
                        <TextBlock x:Name="TxtSlideStatus" Text="" FontSize="10.5" Foreground="#9A88BD" Margin="0,2,0,0"/>
                    </StackPanel>
                    <Button x:Name="BtnPlay" Grid.Column="1" Content="PLAY NOW" Style="{StaticResource PlayBtn}" MinWidth="220"/>
                </Grid>
            </Grid>
        </Grid>
    </Border>
</Window>
"@

$reader = New-Object System.Xml.XmlNodeReader $xaml
$window = [Windows.Markup.XamlReader]::Load($reader)

if ($ValidateOnly) {
    $window.Close()
    Write-Output "KAIXABANK_WPF_OK"
    exit 0
}

# Controls
$titleBar = $window.FindName("TitleBar")
$btnMin = $window.FindName("BtnMin")
$btnClose = $window.FindName("BtnClose")
$txtHw = $window.FindName("TxtHwStatus")
$rbSx = $window.FindName("RbSeriesX")
$rbSs = $window.FindName("RbSeriesS")
$txtExe = $window.FindName("TxtExePath")
$btnBrowse = $window.FindName("BtnBrowse")
$cmbFsr = $window.FindName("CmbFsr")
$cmbSharp = $window.FindName("CmbSharp")
$cmbFg = $window.FindName("CmbFg")
$cmbVsync = $window.FindName("CmbVsync")
$btnWarm = $window.FindName("BtnWarm")
$btnLogs = $window.FindName("BtnLogs")
$btnClean = $window.FindName("BtnCleanTemp")
$btnPlay = $window.FindName("BtnPlay")
$txtStatus = $window.FindName("TxtStatusMsg")
$txtSlide = $window.FindName("TxtSlideStatus")
$bgSlide = $window.FindName("BgSlideImage")
$sunDisc = $window.FindName("SunDisc")

# Populate hardware & controls
$hwParts = New-Object System.Collections.Generic.List[string]
$hwParts.Add($gpuLabel)
if ($vramGb -gt 0) { $hwParts.Add("${vramGb} GB VRAM") }
if ($ramGb -gt 0) { $hwParts.Add("${ramGb} GB RAM") }
$txtHw.Text = $hwParts -join "  |  "

$rbSx.IsChecked = ($profile -ne "series_s")
$rbSs.IsChecked = ($profile -eq "series_s")
$txtExe.Text = $gameExe
$cmbFsr.SelectedIndex = if ($fsrMl -eq "0") { 1 } else { 0 }
$cmbSharp.SelectedIndex = switch ($sharpness) {
    "0.50" { 1 }
    "0.70" { 2 }
    "0.20" { 3 }
    default { 0 }
}
$cmbFg.SelectedIndex = if ($fgMode -eq "0") { 1 } else { 0 }
$cmbVsync.SelectedIndex = if ($vsyncMode -eq "1") { 1 } else { 0 }

# Subtle breathing animation on Vice City sun disc
$sunAnim = New-Object System.Windows.Media.Animation.DoubleAnimation
$sunAnim.From = 0.28
$sunAnim.To = 0.48
$sunAnim.Duration = [TimeSpan]::FromSeconds(4)
$sunAnim.AutoReverse = $true
$sunAnim.RepeatBehavior = [System.Windows.Media.Animation.RepeatBehavior]::Forever
$sunDisc.BeginAnimation([System.Windows.UIElement]::OpacityProperty, $sunAnim)

# Assets slideshow (loads any images dropped into assets/)
$script:slideIndex = 0
$slideFiles = @(Get-ChildItem -LiteralPath $assetsDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -match '^\.(png|jpe?g|bmp|webp)$' })
$loadSlide = {
    if ($slideFiles.Count -gt 0) {
        $f = $slideFiles[$script:slideIndex % $slideFiles.Count]
        try {
            $bmp = New-Object System.Windows.Media.Imaging.BitmapImage
            $bmp.BeginInit()
            $bmp.UriSource = New-Object Uri($f.FullName)
            $bmp.CacheOption = [System.Windows.Media.Imaging.BitmapCacheOption]::OnLoad
            $bmp.EndInit()
            $bgSlide.Source = $bmp
            $bgSlide.Visibility = "Visible"
            $txtSlide.Text = "assets: $($f.Name) ($($script:slideIndex % $slideFiles.Count + 1)/$($slideFiles.Count))"
        } catch {}
    }
}
if ($slideFiles.Count -gt 0) {
    & $loadSlide
    if ($slideFiles.Count -gt 1) {
        $timer = New-Object System.Windows.Threading.DispatcherTimer
        $timer.Interval = [TimeSpan]::FromSeconds(7)
        $timer.Add_Tick({
            $script:slideIndex++
            & $loadSlide
        })
        $timer.Start()
    }
}

$saveSettings = {
    $selProf = if ($rbSs.IsChecked) { "series_s" } else { "series_x" }
    $selFsr = if ($cmbFsr.SelectedIndex -eq 1) { "0" } else { "1" }
    $selSharp = switch ($cmbSharp.SelectedIndex) {
        1 { "0.50" }
        2 { "0.70" }
        3 { "0.20" }
        default { "0.35" }
    }
    $selFg = if ($cmbFg.SelectedIndex -eq 1) { "0" } else { "1" }
    $selVsync = if ($cmbVsync.SelectedIndex -eq 1) { "1" } else { "0" }

    $prefsText = @(
        ('set "KAIXABANK_PROFILE={0}"' -f $selProf),
        ('set "KAIXABANK_FSR_ML={0}"' -f $selFsr),
        ('set "KAIXABANK_SHARPNESS={0}"' -f $selSharp),
        ('set "KAIXABANK_FG={0}"' -f $selFg),
        ('set "KAIXABANK_VSYNC={0}"' -f $selVsync)
    ) -join "`r`n"
    [System.IO.File]::WriteAllText($prefsFile, $prefsText + "`r`n", $utf8NoBom)

    $chosenExe = $txtExe.Text.Trim()
    if ($chosenExe -and (Test-Path -LiteralPath $chosenExe -PathType Leaf)) {
        $chosenDir = Split-Path -Path $chosenExe -Parent
        $chosenName = Split-Path -Path $chosenExe -Leaf
        $cfgText = @(
            '@echo off',
            'REM kaixabank - game path',
            ('set "GAME_DIR={0}"' -f $chosenDir),
            ('set "GAME_EXE=%GAME_DIR%\{0}"' -f $chosenName)
        ) -join "`r`n"
        [System.IO.File]::WriteAllText($configFile, $cfgText + "`r`n", $utf8NoBom)
    }
}

$titleBar.Add_MouseLeftButtonDown({ $window.DragMove() })
$btnMin.Add_Click({ $window.WindowState = "Minimized" })
$btnClose.Add_Click({
    $window.Tag = "CANCEL"
    $window.Close()
})

$btnBrowse.Add_Click({
    $dlg = New-Object System.Windows.Forms.OpenFileDialog
    $dlg.Title = "kaixabank - Select game executable (.exe)"
    $dlg.Filter = "Executables (*.exe)|*.exe|All Files (*.*)|*.*"
    if ($txtExe.Text -and (Test-Path (Split-Path $txtExe.Text -Parent))) {
        $dlg.InitialDirectory = Split-Path $txtExe.Text -Parent
    }
    if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
        $txtExe.Text = $dlg.FileName
        $txtStatus.Text = "Selected executable: $(Split-Path $dlg.FileName -Leaf)"
    }
})

$btnWarm.Add_Click({
    $warmBat = Join-Path $RootDir "warm_shaders.bat"
    if (Test-Path -LiteralPath $warmBat) {
        Start-Process -FilePath "cmd.exe" -ArgumentList "/c `"$warmBat`"" -WorkingDirectory $RootDir
        $txtStatus.Text = "Shader pre-compiler started."
    }
})

$btnLogs.Add_Click({
    $logsDir = Join-Path $RootDir "logs"
    if (-not (Test-Path -LiteralPath $logsDir)) { New-Item -ItemType Directory -Path $logsDir -Force | Out-Null }
    Start-Process explorer.exe "`"$logsDir`""
})

$btnClean.Add_Click({
    # Clean temporary reports/logs only - NEVER touch cache\ shader cache!
    $logsDir = Join-Path $RootDir "logs"
    $removed = 0
    if (Test-Path -LiteralPath $logsDir) {
        Get-ChildItem -LiteralPath $logsDir -File -ErrorAction SilentlyContinue | Where-Object {
            $_.Name -match '^bug_report_.*\.txt$|^last_run\.log$'
        } | ForEach-Object {
            Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
            $removed++
        }
    }
    $txtStatus.Text = "Temp cleanup completed ($removed files removed in logs\). Shader cache intact."
})

$btnPlay.Add_Click({
    $chosenExe = $txtExe.Text.Trim()
    if (-not $chosenExe -or -not (Test-Path -LiteralPath $chosenExe -PathType Leaf)) {
        [System.Windows.MessageBox]::Show("Select a valid executable (.exe) before launching.", "kaixabank", "OK", "Warning") | Out-Null
        return
    }
    & $saveSettings
    $window.Tag = "PLAY"
    $window.Close()
})

[void]$window.ShowDialog()
if ($window.Tag -eq "PLAY") {
    exit 10
}
exit 0
