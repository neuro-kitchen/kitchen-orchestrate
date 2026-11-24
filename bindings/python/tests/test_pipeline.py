import json

import pytest

import orch


def test_pipeline_order_and_errors():
    spec = {
        "schema_version": 1,
        "trigger": {"kind": "raw/spikeglx"},
        "steps": [
            {"id": "sort", "tool": "dspk", "operation": "sort", "inputs": {"recording": "convert.nwb"}},
            {"id": "convert", "tool": "neuro-convert", "operation": "convert", "inputs": {"recording": "trigger"}},
        ],
    }
    assert orch.pipeline.order(json.dumps(spec)) == ["convert", "sort"]
    spec["steps"][1]["inputs"] = {"recording": "sort.units"}
    with pytest.raises(ValueError, match="cycle"):
        orch.pipeline.order(json.dumps(spec))
