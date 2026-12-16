use leptos::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn create_chart(canvas_id: &str, config_json: &str) {
    let js = format!(
        "if(!window.__charts) window.__charts = {{}};\
         if(window.__charts['{id}']) window.__charts['{id}'].destroy();\
         var el = document.getElementById('{id}');\
         if(el) window.__charts['{id}'] = new Chart(el.getContext('2d'), {cfg});",
        id = canvas_id,
        cfg = config_json
    );
    js_sys::eval(&js).ok();
}

static CHART_COUNTER: AtomicU32 = AtomicU32::new(0);
fn next_chart_id(prefix: &str) -> String {
    let n = CHART_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}", prefix, n)
}

#[component]
pub fn LineChart(
    data: Vec<(f64, f64)>,
    #[prop(default = "Response Time (ms)")] label: &'static str,
) -> impl IntoView {
    let chart_id = next_chart_id("line");
    let chart_id_clone = chart_id.clone();

    let labels_json = serde_json::to_string(
        &data.iter().enumerate().map(|(i, _)| format!("{}", i + 1)).collect::<Vec<_>>()
    ).unwrap_or_default();
    let values_json = serde_json::to_string(
        &data.iter().map(|(_, y)| *y).collect::<Vec<_>>()
    ).unwrap_or_default();

    Effect::new(move |_| {
        let config = build_line_config(&labels_json, &values_json, label);
        let id = chart_id_clone.clone();
        gloo::timers::callback::Timeout::new(50, move || {
            create_chart(&id, &config);
        }).forget();
    });

    view! {
        <div class="w-full h-full">
            <canvas id=chart_id></canvas>
        </div>
    }
}

fn build_line_config(labels: &str, values: &str, label: &str) -> String {
    format!(
        concat!(
            r#"{{"type":"line","data":{{"labels":{labels},"datasets":[{{"label":"{label}","data":{values},"#,
            r#""borderColor":"rgb(124,58,237)","backgroundColor":"rgba(124,58,237,0.08)","#,
            r#""fill":true,"tension":0.35,"pointRadius":0,"pointHoverRadius":4,"borderWidth":2}}]}},"#,
            r#""options":{{"responsive":true,"maintainAspectRatio":false,"#,
            r#""plugins":{{"legend":{{"display":false}},"tooltip":{{"backgroundColor":"rgb(30,41,59)","#,
            r#""titleColor":"rgb(241,245,249)","bodyColor":"rgb(148,163,184)","#,
            r#""borderColor":"rgb(51,65,85)","borderWidth":1,"padding":10,"displayColors":false}}}},"#,
            r#""scales":{{"x":{{"display":true,"grid":{{"color":"rgba(51,65,85,0.3)"}},"#,
            r#""ticks":{{"color":"rgb(100,116,139)","maxTicksLimit":8,"font":{{"size":10}}}}}},"#,
            r#""y":{{"display":true,"grid":{{"color":"rgba(51,65,85,0.3)"}},"#,
            r#""ticks":{{"color":"rgb(100,116,139)","font":{{"size":10}}}}}}}}}}}}"#
        ),
        labels = labels,
        values = values,
        label = label,
    )
}

#[component]
pub fn BarChart(
    data: Vec<(String, f64)>,
    #[prop(default = "rgb(124,58,237)")] color: &'static str,
) -> impl IntoView {
    let chart_id = next_chart_id("bar");
    let chart_id_clone = chart_id.clone();

    let labels_json = serde_json::to_string(
        &data.iter().map(|(l, _)| l.clone()).collect::<Vec<_>>()
    ).unwrap_or_default();
    let values_json = serde_json::to_string(
        &data.iter().map(|(_, v)| *v).collect::<Vec<_>>()
    ).unwrap_or_default();
    let color = color.to_string();

    Effect::new(move |_| {
        let config = build_bar_config(&labels_json, &values_json, &color);
        let id = chart_id_clone.clone();
        gloo::timers::callback::Timeout::new(50, move || {
            create_chart(&id, &config);
        }).forget();
    });

    view! {
        <div class="w-full h-full">
            <canvas id=chart_id></canvas>
        </div>
    }
}

fn build_bar_config(labels: &str, values: &str, color: &str) -> String {
    format!(
        concat!(
            r#"{{"type":"bar","data":{{"labels":{labels},"datasets":[{{"data":{values},"#,
            r#""backgroundColor":"{color}","borderColor":"{color}","borderWidth":1,"#,
            r#""borderRadius":4,"maxBarThickness":40}}]}},"#,
            r#""options":{{"responsive":true,"maintainAspectRatio":false,"#,
            r#""plugins":{{"legend":{{"display":false}},"tooltip":{{"backgroundColor":"rgb(30,41,59)","#,
            r#""titleColor":"rgb(241,245,249)","bodyColor":"rgb(148,163,184)","#,
            r#""borderColor":"rgb(51,65,85)","borderWidth":1,"padding":10}}}},"#,
            r#""scales":{{"x":{{"display":true,"grid":{{"display":false}},"#,
            r#""ticks":{{"color":"rgb(100,116,139)","font":{{"size":10}},"maxRotation":45}}}},"#,
            r#""y":{{"display":true,"grid":{{"color":"rgba(51,65,85,0.3)"}},"#,
            r#""ticks":{{"color":"rgb(100,116,139)","font":{{"size":10}}}}}}}}}}}}"#
        ),
        labels = labels,
        values = values,
        color = color,
    )
}

#[component]
pub fn DoughnutChart(data: Vec<(String, f64)>) -> impl IntoView {
    let chart_id = next_chart_id("doughnut");
    let chart_id_clone = chart_id.clone();

    let labels: Vec<String> = data.iter().map(|(l, _)| l.clone()).collect();
    let values: Vec<f64> = data.iter().map(|(_, v)| *v).collect();

    let colors: Vec<&str> = labels.iter().map(|l| {
        match l.as_str() {
            "Healthy" => "rgb(34,197,94)",
            "Degraded" => "rgb(245,158,11)",
            "Unhealthy" => "rgb(239,68,68)",
            "Unknown" => "rgb(100,116,139)",
            _ => "rgb(124,58,237)",
        }
    }).collect();

    let labels_json = serde_json::to_string(&labels).unwrap_or_default();
    let values_json = serde_json::to_string(&values).unwrap_or_default();
    let colors_json = serde_json::to_string(&colors).unwrap_or_default();

    Effect::new(move |_| {
        let config = build_doughnut_config(&labels_json, &values_json, &colors_json);
        let id = chart_id_clone.clone();
        gloo::timers::callback::Timeout::new(50, move || {
            create_chart(&id, &config);
        }).forget();
    });

    view! {
        <div class="w-full h-full">
            <canvas id=chart_id></canvas>
        </div>
    }
}

fn build_doughnut_config(labels: &str, values: &str, colors: &str) -> String {
    format!(
        concat!(
            r#"{{"type":"doughnut","data":{{"labels":{labels},"datasets":[{{"data":{values},"#,
            r#""backgroundColor":{colors},"borderColor":"rgb(15,22,41)","borderWidth":3,"hoverOffset":6}}]}},"#,
            r#""options":{{"responsive":true,"maintainAspectRatio":false,"cutout":"65%","#,
            r#""plugins":{{"legend":{{"position":"right","labels":{{"color":"rgb(148,163,184)","#,
            r#""padding":16,"usePointStyle":true,"pointStyleWidth":8,"font":{{"size":12}}}}}},"#,
            r#""tooltip":{{"backgroundColor":"rgb(30,41,59)","titleColor":"rgb(241,245,249)","#,
            r#""bodyColor":"rgb(148,163,184)","borderColor":"rgb(51,65,85)","borderWidth":1,"padding":10}}}}}}}}"#
        ),
        labels = labels,
        values = values,
        colors = colors,
    )
}
