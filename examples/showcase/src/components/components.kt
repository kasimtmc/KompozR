// The components screen: every component KompozR has beyond Material's, in groups (state, layout, scrolling,
// graphics, drawing, input, text, platform, the libraries, security, haptics, charts, QR codes, the clipboard, notifications, picture-in-picture, mpv, mouse scrolling, permissions and storage, smooth scaling, motion, desktop services), each group under a header that stays at
// the top while its sections pass; the chips above jump to a group.

// A group of sections: its title, and its sections' names (each section composed by its name: ComponentSection).
data class ComponentGroup(val title: String, val sections: List<String>)

// The groups, in the screen's order. Sections that need a mouse (a right click, a pointer's icon) only where there is
// one: desktops and browsers.
val componentGroups: List<ComponentGroup> = listOf(
    ComponentGroup("Durum ve eşzamanlılık", listOf("StateFlowSection", "FlowSearchSection", "ChannelSection", "MovableContentSection", "LifecycleSection", "ChatSection")),
    ComponentGroup("Düzen", listOf("LayoutSection", "FlexBoxSection", "GridSection", "PositionSection", "ZIndexSection", "ListDetailSection", "SupportingPaneSection", "SplitPaneSection", "TreeSection", "DataTableSection")),
    ComponentGroup("Kaydırma ve listeler", listOf("LayoutInfoSection", "PagerSection", "HorizontalGridSection", "SnapRowSection", "CarouselSection", "FlingSection", "ScrollableSection", "OverscrollSection", "ScrollbarSection", "NestedScrollSection", "PullToRefreshSection", "BringIntoViewSection", "PredictiveBackSection", "DrawersSection")),
    ComponentGroup("Grafik ve animasyon", listOf("AnimationsSection", "ProgressSection", "SharedElementSection", "ShapesSection", "MaterialShapesSection", "ImagesSection", "AsyncImageSection", "BlendModeSection", "TileModeSection", "ColorSpaceSection", "BlurSection", "ColorVectorSection", "IconButtons", "IconGallery")),
    ComponentGroup("Çizim", listOf("DrawingSection", "CanvasSection")),
    ComponentGroup("Girdi", if (onAndroid) listOf("PointerPassSection", "CustomIndicationSection", "SelectableTextSection", "TextToolbarSection", "MultiTouchSection", "KeyboardSection", "DragAndDropSection", "ContentReceiverSection")
        else listOf("PointerPassSection", "CustomIndicationSection", "ContextMenuSection", "PointerSection", "SelectableTextSection", "TextToolbarSection", "MultiTouchSection", "KeyboardSection", "DragAndDropSection", "ContentReceiverSection")),
    ComponentGroup("Metin", listOf("TextSection", "TextMeasureSection", "RichTextSection", "MarkdownSection", "ChipTextFieldSection")),
    ComponentGroup("Platform", listOf("PlatformServicesSection", "FileDialogsSection", "WindowsSection", "WebViewSection", "VideoPlayerSection", "AudioPlayerSection")),
    ComponentGroup("Kütüphaneler", listOf("DisclosureSection", "PlaceholderSection", "ToastSection", "ZoomableSection", "RatingSection", "StepperSection", "BreadcrumbSection", "ColorPickerSection")),
    ComponentGroup("Güvenlik", listOf("SecuritySection", "SecretStoreSection")),
    ComponentGroup("Titreşim", listOf("HapticsSection")),
    ComponentGroup("Çizelgeler", listOf("LineChartSection", "ColumnChartSection", "CombinedChartSection", "ScrollingChartSection", "CandlestickChartSection", "PieChartSection")),
    ComponentGroup("QR kodları", listOf("QrCodeSection")),
    ComponentGroup("Pano", listOf("ClipboardHistorySection")),
    ComponentGroup("Bildirimler", listOf("NotificationsSection")),
    // (stage 19: the last groups, the sections before them shot as they were)
    ComponentGroup("Resim içinde resim", listOf("PictureInPictureSection")),
    ComponentGroup("mpv", listOf("MpvSection")),
    ComponentGroup("Fareyle kaydırma", listOf("MouseScrollSection")),
    ComponentGroup("İzinler ve depolama", listOf("PermissionsSection", "StorageVolumesSection")),
    ComponentGroup("Akıcı ölçekleme", listOf("SmoothScalingSection")),
    ComponentGroup("Hareket", listOf("MotionIndicatorsSection", "MotionThumbsSection", "TrackMarksSection")),
    ComponentGroup("Masaüstü hizmetleri", listOf("DesktopServicesSection")),
)

// A section by its name.
@Kompozable
fun ComponentSection(name: String) {
    when (name) {
        "StateFlowSection" -> StateFlowSection()
        "FlowSearchSection" -> FlowSearchSection()
        "ChannelSection" -> ChannelSection()
        "MovableContentSection" -> MovableContentSection()
        "LifecycleSection" -> LifecycleSection()
        "ChatSection" -> ChatSection()
        "LayoutSection" -> LayoutSection()
        "FlexBoxSection" -> FlexBoxSection()
        "GridSection" -> GridSection()
        "PositionSection" -> PositionSection()
        "ZIndexSection" -> ZIndexSection()
        "ListDetailSection" -> ListDetailSection()
        "SupportingPaneSection" -> SupportingPaneSection()
        "SplitPaneSection" -> SplitPaneSection()
        "TreeSection" -> TreeSection()
        "DataTableSection" -> DataTableSection()
        "LayoutInfoSection" -> LayoutInfoSection()
        "PagerSection" -> PagerSection()
        "HorizontalGridSection" -> HorizontalGridSection()
        "SnapRowSection" -> SnapRowSection()
        "CarouselSection" -> CarouselSection()
        "FlingSection" -> FlingSection()
        "ScrollableSection" -> ScrollableSection()
        "OverscrollSection" -> OverscrollSection()
        "ScrollbarSection" -> ScrollbarSection()
        "NestedScrollSection" -> NestedScrollSection()
        "PullToRefreshSection" -> PullToRefreshSection()
        "BringIntoViewSection" -> BringIntoViewSection()
        "PredictiveBackSection" -> PredictiveBackSection()
        "DrawersSection" -> DrawersSection()
        "AnimationsSection" -> AnimationsSection()
        "ProgressSection" -> ProgressSection()
        "SharedElementSection" -> SharedElementSection()
        "ShapesSection" -> ShapesSection()
        "MaterialShapesSection" -> MaterialShapesSection()
        "ImagesSection" -> ImagesSection()
        "AsyncImageSection" -> AsyncImageSection()
        "BlendModeSection" -> BlendModeSection()
        "TileModeSection" -> TileModeSection()
        "ColorSpaceSection" -> ColorSpaceSection()
        "BlurSection" -> BlurSection()
        "ColorVectorSection" -> ColorVectorSection()
        "IconButtons" -> IconButtons()
        "IconGallery" -> IconGallery()
        "DrawingSection" -> DrawingSection()
        "CanvasSection" -> CanvasSection()
        "PointerPassSection" -> PointerPassSection()
        "CustomIndicationSection" -> CustomIndicationSection()
        "ContextMenuSection" -> ContextMenuSection()
        "PointerSection" -> PointerSection()
        "SelectableTextSection" -> SelectableTextSection()
        "TextToolbarSection" -> TextToolbarSection()
        "MultiTouchSection" -> MultiTouchSection()
        "KeyboardSection" -> KeyboardSection()
        "DragAndDropSection" -> DragAndDropSection()
        "ContentReceiverSection" -> ContentReceiverSection()
        "TextSection" -> TextSection()
        "TextMeasureSection" -> TextMeasureSection()
        "RichTextSection" -> RichTextSection()
        "MarkdownSection" -> MarkdownSection()
        "ChipTextFieldSection" -> ChipTextFieldSection()
        "PlatformServicesSection" -> PlatformServicesSection()
        "FileDialogsSection" -> FileDialogsSection()
        "WindowsSection" -> WindowsSection()
        "WebViewSection" -> WebViewSection()
        "VideoPlayerSection" -> VideoPlayerSection()
        "AudioPlayerSection" -> AudioPlayerSection()
        "DisclosureSection" -> DisclosureSection()
        "PlaceholderSection" -> PlaceholderSection()
        "ToastSection" -> ToastSection()
        "ZoomableSection" -> ZoomableSection()
        "RatingSection" -> RatingSection()
        "StepperSection" -> StepperSection()
        "BreadcrumbSection" -> BreadcrumbSection()
        "ColorPickerSection" -> ColorPickerSection()
        "QrCodeSection" -> QrCodeSection()
        "SecuritySection" -> SecuritySection()
        "SecretStoreSection" -> SecretStoreSection()
        "HapticsSection" -> HapticsSection()
        "LineChartSection" -> LineChartSection()
        "ColumnChartSection" -> ColumnChartSection()
        "CombinedChartSection" -> CombinedChartSection()
        "ScrollingChartSection" -> ScrollingChartSection()
        "CandlestickChartSection" -> CandlestickChartSection()
        "PieChartSection" -> PieChartSection()
        "ClipboardHistorySection" -> ClipboardHistorySection()
        "NotificationsSection" -> NotificationsSection()
        "PictureInPictureSection" -> PictureInPictureSection()
        "MpvSection" -> MpvSection()
        "MouseScrollSection" -> MouseScrollSection()
        "PermissionsSection" -> PermissionsSection()
        "StorageVolumesSection" -> StorageVolumesSection()
        "SmoothScalingSection" -> SmoothScalingSection()
        "MotionIndicatorsSection" -> MotionIndicatorsSection()
        "MotionThumbsSection" -> MotionThumbsSection()
        "TrackMarksSection" -> TrackMarksSection()
        "DesktopServicesSection" -> DesktopServicesSection()
    }
}

@Kompozable
fun ComponentsScreen(modifier: Modifier) {
    // A LazyColumn, as Compose has a long list: only the sections in view (and a little past them) are composed,
    // laid out and drawn; one scrolled away leaves the composition.
    val groups = componentGroups
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val cs = MaterialTheme.colorScheme
    // Where each group's header is in the list (a header, then its sections).
    val starts = remember(groups.size) {
        var at = 0
        groups.map { g ->
            val start = at
            at += 1 + g.sections.size
            start
        }
    }
    Column(modifier = modifier) {
        LazyRow(modifier = Modifier.fillMaxWidth(), contentPadding = PaddingValues(16.dp, 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(groups.size) { i ->
                AssistChip(onClick = { scope.launch { list.animateScrollToItem(starts[i]) } }, label = { Text(groups[i].title) })
            }
        }
        LazyColumn(modifier = Modifier.fillMaxWidth().weight(1f), state = list, contentPadding = PaddingValues(20.dp, 0.dp, 20.dp, 20.dp),
                   verticalArrangement = Arrangement.spacedBy(16.dp)) {
            for (group in groups) {
                stickyHeader(key = "grup " + group.title) {
                    Text(group.title, modifier = Modifier.fillMaxWidth().background(cs.surface).padding(4.dp, 8.dp),
                         color = cs.primary, style = MaterialTheme.typography.titleSmall)
                }
                for (name in group.sections) item(key = name) { ComponentSection(name) }
            }
        }
    }
}
