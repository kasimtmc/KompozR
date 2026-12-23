@Kompozable
fun C(onSave: () -> Unit) {
    SmoothScaling(policy = SmoothScalingDefaults.desktop()) {
        Text("Title", fontSize = fluid(18.sp, 28.sp))
        Spacer(Modifier.height(fluid(8.dp, 24.dp)))
        val wide = currentSmoothWindowSizeClass().isWidthAtLeastBreakpoint(600)
        AdaptiveRow(overflow = if (wide) Overflow.Wrap else Overflow.Menu) {
            Button(onClick = onSave, modifier = Modifier.overflowPriority(1).smoothReflow()) { Text("Save") }
            TextButton(onClick = {}, modifier = Modifier.minimumTargetSize()) { Text("Share") }
        }
        Text("Body", modifier = Modifier.readableWidth(maxCharacters = 60))
    }
    val policy = SmoothScalingPolicy(minWidth = 320.dp, windowMinSize = WindowMinSize.Fixed(DpSize(400.dp, 300.dp)), input = TargetInput.Touch)
}
