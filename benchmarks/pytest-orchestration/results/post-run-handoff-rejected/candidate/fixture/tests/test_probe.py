from pathlib import Path

def test_mutate():
    Path("/home/user/workspace/repo/.amp/in/python/handoff-wrapper-control/candidate/ready").touch()
