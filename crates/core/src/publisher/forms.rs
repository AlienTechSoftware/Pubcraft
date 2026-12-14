//! Office's numbered shapes, as the shapes the gallery knows by name.

use craft_drawingml::preset;

/// The shapes from number 1 on ([MS-ODRAW] 2.4.24).
const FIRST: &str = "rect roundRect ellipse diamond triangle rtTriangle parallelogram trapezoid hexagon octagon plus star5 \
    rightArrow rightArrow homePlate cube wedgeRoundRectCallout star16 arc line plaque can donut rect";

/// From number 32 on.
const LATER: &str = "line bentConnector2 bentConnector3 bentConnector3 bentConnector3 curvedConnector3 curvedConnector3 \
    curvedConnector3 curvedConnector3 callout1 callout2 callout3 accentCallout1 accentCallout2 accentCallout3 borderCallout1 \
    borderCallout2 borderCallout3 accentBorderCallout1 accentBorderCallout2 accentBorderCallout3 ribbon ribbon2 chevron pentagon \
    noSmoking star8 star16 star32 wedgeRectCallout wedgeRoundRectCallout wedgeEllipseCallout wave foldedCorner leftArrow \
    downArrow upArrow leftRightArrow upDownArrow irregularSeal1 irregularSeal2 lightningBolt heart rect quadArrow \
    leftArrowCallout rightArrowCallout upArrowCallout downArrowCallout leftRightArrowCallout upDownArrowCallout \
    quadArrowCallout bevel leftBracket rightBracket leftBrace rightBrace leftUpArrow bentUpArrow bentArrow star24 \
    stripedRightArrow notchedRightArrow blockArc smileyFace verticalScroll horizontalScroll circularArrow circularArrow \
    uturnArrow curvedRightArrow curvedLeftArrow curvedUpArrow curvedDownArrow cloudCallout ellipseRibbon ellipseRibbon2 \
    flowChartProcess flowChartDecision flowChartInputOutput flowChartPredefinedProcess flowChartInternalStorage \
    flowChartDocument flowChartMultidocument flowChartTerminator flowChartPreparation flowChartManualInput \
    flowChartManualOperation flowChartConnector flowChartPunchedCard flowChartPunchedTape flowChartSummingJunction flowChartOr \
    flowChartCollate flowChartSort flowChartExtract flowChartMerge flowChartOfflineStorage flowChartOnlineStorage \
    flowChartMagneticTape flowChartMagneticDisk flowChartMagneticDrum flowChartDisplay flowChartDelay";

/// From number 176 on.
const LAST: &str = "flowChartAlternateProcess flowChartOffpageConnector callout1 accentCallout1 borderCallout1 \
    accentBorderCallout1 leftRightUpArrow sun moon bracketPair bracePair star4 doubleWave actionButtonBlank actionButtonHome \
    actionButtonHelp actionButtonInformation actionButtonForwardNext actionButtonBackPrevious actionButtonEnd \
    actionButtonBeginning actionButtonReturn actionButtonDocument actionButtonSound actionButtonMovie";

/// The warps of WordArt, from number 136 on.
const WARPS: &str = "textPlain textStop textTriangle textTriangleInverted textChevron textChevronInverted textRingInside \
    textRingOutside textArchUp textArchDown textCircle textButton textArchUpPour textArchDownPour textCirclePour textButtonPour \
    textCurveUp textCurveDown textCascadeUp textCascadeDown textWave1 textWave2 textDoubleWave1 textWave4 textInflate textDeflate \
    textInflateBottom textDeflateBottom textInflateTop textDeflateTop textDeflateInflate textDeflateInflateDeflate textFadeRight \
    textFadeLeft textFadeUp textFadeDown textSlantUp textSlantDown textCanUp textCanDown";

fn nth(names: &'static str, form: u16, first: u16) -> Option<&'static str> {
    names.split_whitespace().nth(usize::from(form.checked_sub(first)?))
}

/// The shape with number `form`, or `None` for what has an outline of its own.
pub fn name(form: u16) -> Option<&'static str> {
    nth(LAST, form, 176).or_else(|| nth(LATER, form, 32)).or_else(|| nth(FIRST, form, 1))
}

/// The warp of WordArt with number `form`.
pub fn warp(form: u16) -> Option<&'static str> {
    nth(WARPS, form, 136)
}

/// The handles of shape `name`, `w` by `h`, from those of the old drawings, which count in 21600ths
/// of the width or height. Empty for the shape's usual look.
pub fn adjust(name: &str, old: &[Option<i32>; 8], w: f64, h: f64) -> Vec<f64> {
    const FULL: f64 = 21_600.0;
    let at = |i: usize, usual: f64| old[i].map_or(usual, f64::from) / FULL;
    let given = old.iter().any(Option::is_some);
    let short = w.min(h).max(0.01);
    let share = |v: f64| (v * 100_000.0).round();
    match name {
        // These count along the shape where the new ones count along its shorter side, so even the
        // usual look has to be worked out.
        "rightArrow" | "notchedRightArrow" | "stripedRightArrow" => {
            vec![share(1.0 - 2.0 * at(1, 5400.0)), share((1.0 - at(0, 16_200.0)) * w / short)]
        }
        "leftArrow" => vec![share(1.0 - 2.0 * at(1, 5400.0)), share(at(0, 5400.0) * w / short)],
        "downArrow" => vec![share(1.0 - 2.0 * at(1, 5400.0)), share((1.0 - at(0, 16_200.0)) * h / short)],
        "upArrow" => vec![share(1.0 - 2.0 * at(1, 5400.0)), share(at(0, 5400.0) * h / short)],
        "leftRightArrow" => vec![share(1.0 - 2.0 * at(1, 5400.0)), share(at(0, 4320.0) * w / short)],
        "upDownArrow" => vec![share(1.0 - 2.0 * at(0, 5400.0)), share(at(1, 4320.0) * h / short)],
        "homePlate" | "chevron" => vec![share((1.0 - at(0, 16_200.0)) * w / short)],
        "parallelogram" | "trapezoid" | "hexagon" => vec![share(at(0, 5400.0) * w / short)],
        // Their usual look is not that of the new ones.
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" | "cloudCallout" => {
            vec![share(at(0, 1350.0) - 0.5), share(at(1, 25_920.0) - 0.5)]
        }
        "foldedCorner" => vec![share(1.0 - at(0, 18_900.0))],
        "noSmoking" => vec![share(at(0, 2700.0))],
        "leftBracket" | "rightBracket" => vec![share(at(0, 1800.0) * h / short)],
        _ if !given => Vec::new(),
        "roundRect" | "plaque" | "octagon" | "plus" | "cube" | "bevel" | "can" | "bracketPair" | "bracePair" | "verticalScroll"
        | "horizontalScroll" | "sun" | "moon" | "donut" | "triangle" => {
            let usual = preset::info(name).and_then(|p| p.defaults.first()).map_or(0.0, |v| *v / 100_000.0 * FULL);
            vec![share(at(0, usual))]
        }
        "star4" => vec![share(0.5 - at(0, 8100.0))],
        "star8" => vec![share(0.5 - at(0, 2538.0))],
        "star16" | "star24" | "star32" => vec![share(0.5 - at(0, 2700.0))],
        "leftBrace" | "rightBrace" => vec![share(at(0, 1800.0) * h / short), share(at(1, 10_800.0))],
        "bentConnector3" | "curvedConnector3" => vec![share(at(0, 10_800.0))],
        n if n.contains("allout") && n.ends_with(['1', '2', '3']) => {
            // Each point the other way round, and the last first.
            let usual = preset::info(n).map_or(&[][..], |p| p.defaults);
            let last = usual.len().min(8);
            usual.iter().take(last).enumerate().map(|(i, u)| old[last - 1 - i].map_or(*u, |v| share(f64::from(v) / FULL))).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_names_a_shape_there_is() {
        for form in 0..=210 {
            if let Some(n) = name(form).filter(|_| warp(form).is_none()) {
                assert!(preset::info(n).is_some(), "{form}: {n}");
                let adj = adjust(n, &[None; 8], 90.0, 60.0);
                assert!(preset::build(n, 90.0, 60.0, &adj).is_some(), "{n}");
            }
            if let Some(w) = warp(form) {
                assert!(craft_drawingml::warp::is_supported(w), "{form}: {w}");
            }
        }
        let names =
            [(0, None), (20, Some("line")), (74, Some("heart")), (75, Some("rect")), (106, Some("cloudCallout")), (135, Some("flowChartDelay"))];
        let more = [(176, Some("flowChartAlternateProcess")), (187, Some("star4")), (200, Some("actionButtonMovie")), (202, None)];
        for (form, n) in names.into_iter().chain(more) {
            assert_eq!(name(form), n, "{form}");
        }
        assert_eq!((name(140), warp(135), warp(136), warp(175), warp(176)), (None, None, Some("textPlain"), Some("textCanDown"), None));
    }

    #[test]
    fn handles_are_moved_to_the_new_measure() {
        // A head a quarter of the width, on an arrow twice as wide as it is high.
        assert_eq!(adjust("rightArrow", &[None; 8], 80.0, 40.0), [50_000.0, 50_000.0]);
        let mut own = [None; 8];
        own[0] = Some(8640);
        assert_eq!(adjust("roundRect", &own, 90.0, 60.0), [40_000.0]);
        assert!(adjust("roundRect", &[None; 8], 90.0, 60.0).is_empty());
    }
}
