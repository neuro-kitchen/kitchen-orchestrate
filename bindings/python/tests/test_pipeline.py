import json

import pytest

import orch


def test_pipeline_order_and_errors():
    spec = {"schema_version": 1, "nodes": [
        {"id": "b", "op": "scale", "inputs": ["a"]},
        {"id": "a", "op": "scale", "inputs": ["input"]},
    ]}
    assert orch.pipeline.order(json.dumps(spec)) == ["a", "b"]
    spec["nodes"][1]["inputs"] = ["b"]
    with pytest.raises(ValueError, match="cycle"):
        orch.pipeline.order(json.dumps(spec))
